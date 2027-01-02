// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;
use bonk_hal::{Bus, Disk, DiskKind, Lang};

use super::*;
use crate::browse::BrowseMessage;
use crate::burn::{BurnMessage, Burned};
use crate::catalog::CatalogState;
use crate::event::{Event, Outcome, VaultDone};
use crate::model::WRITE_DELAY;
use crate::report::Report;
use crate::vault::VaultMessage;

const DRIVE: &str = "usb-key";
const BURNER: &str = "usb-burner";

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn one_in(&mut self, sides: u64) -> bool {
        self.roll(sides) == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Write,
    Burn,
    Trial,
    Prepare,
    Add,
    Update,
    Download,
}

#[derive(Debug, Clone, Copy)]
struct Step {
    shown: Option<Phase>,
    touches: bool,
    stops: bool,
}

const fn step(phase: Phase) -> Step {
    Step {
        shown: Some(phase),
        touches: false,
        stops: true,
    }
}

const fn touching(phase: Phase, stops: bool) -> Step {
    Step {
        shown: Some(phase),
        touches: true,
        stops,
    }
}

const READY: Step = Step {
    shown: None,
    touches: false,
    stops: true,
};

impl Kind {
    fn steps(self) -> Vec<Step> {
        use Phase::{Authorize, Close, Download, Flush, Source, Verify, Write};
        let after = |step: Step, stops| Step { stops, ..step };
        let steps = match self {
            Self::Write => vec![
                step(Source),
                step(Authorize),
                touching(Write, true),
                step(Flush),
                step(Verify),
                step(Source),
            ],
            Self::Burn | Self::Trial => vec![
                step(Source),
                touching(Write, false),
                after(step(Close), false),
                step(Verify),
                step(Source),
            ],
            Self::Prepare => vec![step(Download), step(Authorize), touching(Write, true)],
            Self::Add => vec![step(Authorize), touching(Write, true), step(Verify)],
            Self::Update => vec![step(Download), step(Authorize), touching(Write, false)],
            Self::Download => vec![step(Download)],
        };
        [READY].into_iter().chain(steps).collect()
    }

    fn message(self, event: Event) -> Message {
        match self {
            Self::Write | Self::Burn | Self::Trial => Message::Write(event),
            Self::Prepare | Self::Add | Self::Update => Message::Vault(VaultMessage::Event(event)),
            Self::Download => Message::Browse(BrowseMessage::DownloadEvent(event)),
        }
    }

    fn done(self) -> Outcome {
        match self {
            Self::Write => Outcome::Done {
                bytes: 1,
                verified: true,
                cache_kept: false,
                gpt_repaired: false,
                secure_boot: None,
                bios_boot: false,
                boots: false,
            },
            Self::Burn | Self::Trial => Outcome::Burned(Burned {
                bytes: 1,
                verified: true,
                erased: false,
                test: self == Self::Trial,
                copies: bonk_ops::job::CopyCount {
                    asked: 1,
                    burned: 1,
                },
                tray: None,
            }),
            Self::Prepare => Outcome::Vault(VaultDone::Prepared),
            Self::Add => Outcome::Vault(VaultDone::Added {
                name: "x.iso".to_owned(),
                bytes: 1,
            }),
            Self::Update => Outcome::Vault(VaultDone::Updated { changed: true }),
            Self::Download => Outcome::Downloaded {
                path: "/x.iso".to_owned(),
                bytes: 1,
            },
        }
    }
}

#[derive(Debug)]
struct Work {
    kind: Kind,
    pid: u32,
    at: usize,
    started: bool,
    listens: bool,
    told: bool,
    touched: bool,
}

impl Work {
    fn now(&self) -> Step {
        self.kind.steps()[self.at]
    }

    fn burned(&self) -> bool {
        let close = |step: &Step| step.shown == Some(Phase::Close);
        let closed = self.kind.steps().iter().position(close);
        closed.is_some_and(|closed| self.at > closed)
    }

    fn goes_on(&mut self, dice: &mut Dice) -> Option<Event> {
        let failed = |code: &str| {
            Some(Event::Finished(Outcome::Failed {
                code: Some(code.to_owned()),
                message: "ended".to_owned(),
            }))
        };
        if !self.started {
            self.started = true;
            return Some(Event::Started(self.pid));
        }
        if !self.listens {
            self.listens = !self.told;
            return if self.told { failed("E4001") } else { None };
        }
        if self.told && self.now().stops {
            return failed("E4003");
        }
        if dice.one_in(16) {
            let refused = !self.touched && dice.one_in(2);
            return failed(if refused { "E2002" } else { "E4001" });
        }
        self.at += 1;
        let steps = self.kind.steps();
        let Some(step) = steps.get(self.at) else {
            self.at -= 1;
            return Some(Event::Finished(self.kind.done()));
        };
        self.touched |= step.touches && self.kind != Kind::Trial;
        step.shown.map(|phase| Event::Progress {
            phase,
            done: 0,
            total: None,
            rate: 0.0,
            copy: None,
        })
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct Seen {
    exits: u32,
    unchanged: u32,
    left_behind: u32,
    burns_awaited: u32,
}

struct World {
    model: Model,
    works: Vec<Work>,
    dice: Dice,
    pids: u32,
    gone: bool,
    seen: Seen,
}

fn plugged() -> Model {
    let drive = Disk {
        id: DRIVE.to_owned(),
        path: "/dev/sdb".to_owned(),
        model: "Key".to_owned(),
        serial: None,
        size_bytes: 16_000_000_000,
        bus: Bus::Usb,
        kind: DiskKind::Physical,
        removable_flag: true,
        logical_block_size: None,
        location: None,
        fs_type: None,
        holders: Vec::new(),
        partitions: Vec::new(),
    };
    let burner = bonk_ops::job::DriveInfo {
        id: BURNER.to_owned(),
        path: "/dev/sr0".to_owned(),
        model: "Burner".to_owned(),
        bus: Bus::Usb,
        families: vec!["CD"],
        records: vec!["CD-R"],
        disc: None,
        capacity_bytes: None,
        mount_points: Vec::new(),
    };
    let mut model = Model {
        lang: Lang::En,
        catalog: CatalogState::Ready(vec![crate::browse::tests::debian()]),
        ..Model::default()
    };
    let _ = model.update(Message::Loaded(Ok(vec![drive])));
    let _ = model.update(Message::Burn(BurnMessage::Drives(Ok(vec![burner]))));
    model.browse.opened = Some("Debian".to_owned());
    model
}

impl World {
    fn new(seed: u64) -> Self {
        Self {
            model: plugged(),
            works: Vec::new(),
            dice: Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            pids: 100,
            gone: false,
            seen: Seen::default(),
        }
    }

    fn tell(&mut self, message: Message) {
        let said = self
            .model
            .close_dialog()
            .map_or_else(String::new, |dialog| dialog.text);
        let works = self.works.len();
        let closes = self.model.closes();
        for effect in self.model.update(message) {
            match effect {
                Effect::CancelWrite(pid) => self.stop(pid),
                Effect::StartWrite(args) if args[0] == "burn" => {
                    let trial = args.iter().any(|arg| arg == "--test");
                    self.born(if trial { Kind::Trial } else { Kind::Burn });
                }
                Effect::StartWrite(_) => self.born(Kind::Write),
                Effect::RunDownload(_) => self.born(Kind::Download),
                Effect::RunVault(args) => match args[1].as_str() {
                    "init" => self.born(Kind::Prepare),
                    "add" => self.born(Kind::Add),
                    "update" => self.born(Kind::Update),
                    other => panic!("vault {other}"),
                },
                Effect::Exit => self.leaves(&said),
                _ => {}
            }
        }
        assert!(
            !closes || self.works.len() <= works,
            "a work is born while closing"
        );
    }

    fn born(&mut self, kind: Kind) {
        self.pids += 1;
        self.works.push(Work {
            kind,
            pid: self.pids,
            at: 0,
            started: false,
            listens: false,
            told: false,
            touched: false,
        });
    }

    fn stop(&mut self, pid: u32) {
        let delivered = !self.dice.one_in(4);
        for work in &mut self.works {
            work.told |= delivered && work.pid == pid;
        }
        if delivered {
            self.tell(Message::StopSent(pid));
        }
    }

    fn leaves(&mut self, said: &str) {
        self.gone = true;
        self.seen.exits += 1;
        self.seen.left_behind += u32::from(!self.works.is_empty());
        for work in &self.works {
            assert!(said.contains("to quit now"), "{work:?}: {said}");
            assert!(
                work.told || said.contains("two minutes"),
                "{work:?} goes on without a stop: {said}"
            );
            let burning = matches!(work.kind, Kind::Burn | Kind::Trial) && !work.now().stops;
            assert!(!burning, "{work:?} left burning: {said}");
        }
    }

    fn works_on(&mut self) {
        if self.works.is_empty() {
            return;
        }
        let which = self.dice.roll(self.works.len() as u64) as usize;
        let mut work = self.works.swap_remove(which);
        let Some(event) = work.goes_on(&mut self.dice) else {
            self.works.push(work);
            return;
        };
        if matches!(event, Event::Finished(_)) {
            self.tell(work.kind.message(event));
            self.told_the_truth(&work);
        } else {
            let message = work.kind.message(event);
            self.works.push(work);
            self.tell(message);
        }
    }

    fn told_the_truth(&mut self, work: &Work) {
        let report = match (work.kind, &self.model.write) {
            (Kind::Download, _) => return,
            (Kind::Write | Kind::Burn | Kind::Trial, WriteState::Finished { outcome, .. }) => {
                Some(Report::of_write(Lang::En, outcome, &self.model.writing))
            }
            _ => self.model.vault_report(),
        };
        let state = report
            .unwrap_or_else(|| panic!("no report of {work:?}"))
            .state
            .unwrap_or_default();
        if state.contains("was not changed") {
            self.seen.unchanged += 1;
            assert!(!work.touched, "{work:?}: {state}");
        }
        if matches!(work.kind, Kind::Burn) {
            let lost = state.contains("incomplete");
            assert!(!lost || (work.touched && !work.burned()), "{work:?}");
            assert!(!state.contains("is burned") || work.burned(), "{work:?}");
        }
        assert_eq!(
            work.kind == Kind::Trial && !state.is_empty(),
            state.contains("test burn"),
            "{work:?}: {state}"
        );
    }

    fn starts(&mut self) {
        let id = if self.dice.one_in(2) { DRIVE } else { BURNER };
        self.model.selected = Some(id.to_owned());
        if !matches!(self.model.write, WriteState::Running { .. }) {
            self.model.write = WriteState::Draft {
                disk_id: id.to_owned(),
                image: "/x.iso".to_owned(),
                hash: String::new(),
                raw: false,
                mbr: false,
                chosen: Instant::now()
                    .checked_sub(WRITE_DELAY)
                    .unwrap_or_else(Instant::now),
            };
            self.model.burn.test = self.dice.one_in(3);
            self.tell(Message::StartWrite);
        }
    }

    fn opens_the_vault(&mut self) {
        if self.model.vault.is_busy() {
            return;
        }
        self.model.selected = Some(DRIVE.to_owned());
        let disk_id = DRIVE.to_owned();
        let prepares = self.dice.one_in(3);
        self.model.vault = if prepares {
            VaultState::Confirming {
                disk_id,
                action: VaultAction::Prepare,
                iso: None,
                asked: Instant::now() - WRITE_DELAY,
            }
        } else {
            self.model.vault_pick = Some(disk_id.clone());
            VaultState::Ready {
                disk_id,
                images: Vec::new(),
            }
        };
        let message = match (prepares, self.dice.one_in(2)) {
            (true, _) => VaultMessage::Confirm,
            (false, true) => VaultMessage::Update,
            (false, false) => VaultMessage::Picked(Some("/x.iso".into())),
        };
        self.tell(Message::Vault(message));
    }

    fn waits(&mut self) {
        let age = [PATIENCE, SILENCE][self.dice.roll(2) as usize];
        if let Closing::Stopping { since } = &mut self.model.closing {
            *since = Instant::now().checked_sub(age).unwrap_or(*since);
        }
    }

    fn turn(&mut self) {
        match self.dice.roll(16) {
            0 => self.starts(),
            1 => self.opens_the_vault(),
            2 => self.tell(Message::Browse(BrowseMessage::Download(
                "debian-live".to_owned(),
            ))),
            3 => self.tell(Message::CancelWrite),
            4 => self.tell(Message::Vault(VaultMessage::Cancel)),
            5 | 6 => self.tell(Message::CloseRequested),
            7 => self.tell(Message::CancelAndClose),
            8 if self.dice.one_in(4) => self.tell(Message::KeepGoing),
            9 => self.waits(),
            _ => self.works_on(),
        }
        if !self.gone {
            self.shows_the_truth();
        }
    }

    fn shows_the_truth(&mut self) {
        let Some(dialog) = self.model.close_dialog() else {
            return;
        };
        let job = self.model.work_at_stake();
        let shown = |work: &&Work| match work.kind {
            Kind::Write | Kind::Burn | Kind::Trial => job == Some(Job::Write),
            Kind::Prepare | Kind::Add | Kind::Update => job == Some(Job::Vault),
            Kind::Download => job == Some(Job::Download),
        };
        let Some(work) = self.works.iter().find(shown) else {
            panic!("{job:?} without its work: {dialog:?}");
        };
        assert!(
            !(work.touched && dialog.text.contains("not been changed")),
            "{work:?}: {}",
            dialog.text
        );
        let held = matches!(work.kind, Kind::Burn | Kind::Trial) && !work.now().stops;
        if held {
            self.seen.burns_awaited += 1;
            assert!(
                dialog.text.contains("It is not interrupted")
                    || dialog.text.contains("it is not interrupted"),
                "{work:?}: {}",
                dialog.text
            );
        }
    }
}

#[test]
fn no_sequence_lies_about_a_drive_or_leaves_a_work_unannounced() {
    let mut total = Seen::default();
    for seed in 1..=4000 {
        let mut world = World::new(seed);
        for _ in 0..120 {
            world.turn();
            if world.gone {
                break;
            }
        }
        total.exits += world.seen.exits;
        total.unchanged += world.seen.unchanged;
        total.left_behind += world.seen.left_behind;
        total.burns_awaited += world.seen.burns_awaited;
    }
    assert!(
        total.exits > 100
            && total.unchanged > 100
            && total.left_behind > 100
            && total.burns_awaited > 100,
        "{total:?}"
    );
}
