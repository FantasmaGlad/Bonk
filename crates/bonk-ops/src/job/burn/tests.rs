#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bonk_core::write::Phase;
use bonk_hal::awake::Awake;
use bonk_hal::{Bus, Disk, EnumerateError, OpenTargetError};
use bonk_optical::sim::{POP_UP, Sim};
use bonk_optical::{BLOCK, Data, Mmc, Scsi, ScsiError};

use super::*;
use crate::job::types::Io;

const CD_R: u16 = 0x09;
const CD_RW: u16 = 0x0A;
const CD_R_BLOCKS: u32 = 359_844;
const DRIVE_ID: &str = "usb-Test_Burner_0001-0:0";

struct Shared(Arc<Mutex<Sim>>);

impl Scsi for Shared {
    fn execute(
        &mut self,
        cdb: &[u8],
        data: Data<'_>,
        timeout: Duration,
    ) -> Result<usize, ScsiError> {
        self.0.lock().unwrap().execute(cdb, data, timeout)
    }
}

struct Bench {
    sim: Arc<Mutex<Sim>>,
    opened: Rc<RefCell<Vec<Access>>>,
    awake: Rc<RefCell<Vec<String>>>,
    mounts: Vec<String>,
    image: PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.image);
    }
}

impl Bench {
    fn new(sim: Sim, name: &str, image: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("bonk-burn-{}-{name}", std::process::id()));
        std::fs::write(&path, image).unwrap();
        Self {
            sim: Arc::new(Mutex::new(sim)),
            opened: Rc::new(RefCell::new(Vec::new())),
            awake: Rc::new(RefCell::new(Vec::new())),
            mounts: Vec::new(),
            image: path,
        }
    }

    fn mounted(mut self, mounts: &[&str]) -> Self {
        self.mounts = mounts.iter().map(|mount| (*mount).to_owned()).collect();
        self
    }

    fn optical(&self) -> Optical {
        let (sim, opened) = (Arc::clone(&self.sim), Rc::clone(&self.opened));
        let mounts = self.mounts.clone();
        Optical {
            drives: Box::new(move || {
                Ok(vec![Drive {
                    mount_points: mounts.clone(),
                    ..drive()
                }])
            }),
            open: Box::new(move |_, access| {
                opened.borrow_mut().push(access);
                let transport: Box<dyn Scsi + Send> = Box::new(Shared(Arc::clone(&sim)));
                Ok(Mmc::new(transport))
            }),
        }
    }

    fn io(&self) -> Io {
        let awake = Rc::clone(&self.awake);
        Io {
            awake: Box::new(move |why| {
                awake.borrow_mut().push(why.to_owned());
                Awake::held(Box::new(()))
            }),
            ..Io::default()
        }
    }

    fn job(&self) -> BurnJob {
        BurnJob {
            drive: DRIVE_ID.to_owned(),
            source: self.image.clone(),
            expected_sha256: None,
            verify: true,
            erase: false,
            dry_run: false,
            yes: true,
            elevation: Elevation::Never,
        }
    }

    fn run(&self, job: &BurnJob) -> (Result<BurnDone, JobError>, Vec<Phase>) {
        self.run_with(job, &self.io())
    }

    fn run_with(&self, job: &BurnJob, io: &Io) -> (Result<BurnDone, JobError>, Vec<Phase>) {
        let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
        let deps = Deps {
            enumerate: &enumerate,
            io,
        };
        let mut phases = Vec::new();
        let result = burn(job, &self.optical(), &deps, &mut |p| {
            if phases.last() != Some(&p.phase) {
                phases.push(p.phase);
            }
            Control::Continue
        });
        (result, phases)
    }
}

fn drive() -> Drive {
    Drive {
        id: DRIVE_ID.to_owned(),
        path: "/dev/sr9".to_owned(),
        model: "Test Burner".to_owned(),
        bus: Bus::Usb,
        records: Vec::new(),
        disc: None,
        mount_points: Vec::new(),
    }
}

fn image(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8 + 1).collect()
}

fn code(result: Result<BurnDone, JobError>) -> Option<Code> {
    result.err().map(|e| e.code)
}

#[test]
fn a_blank_cd_r_is_burned_then_read_back() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "burned", &image(5000));
    let (result, phases) = bench.run(&bench.job());
    let done = result.unwrap();
    assert_eq!(done.event, "result");
    assert_eq!(done.disc.kind, "CD-R");
    assert_eq!(done.image_bytes, 5000);
    assert_eq!(done.burned.map(|b| (b.start_block, b.blocks)), Some((0, 3)));
    assert!(done.verified);
    assert!(matches!(done.tray, Some(Tray::Reloaded)));
    assert!(!bench.sim.lock().unwrap().is_open());
    assert_eq!(
        phases,
        [Phase::Source, Phase::Write, Phase::Close, Phase::Verify]
    );
    let again = bench.run(&bench.job()).0;
    assert_eq!(code(again), Some(Code::DiscRefused));
}

#[test]
fn a_dry_run_reads_the_disc_and_burns_nothing() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "plan", &image(3 * BLOCK));
    let job = BurnJob {
        dry_run: true,
        yes: false,
        ..bench.job()
    };
    let (result, phases) = bench.run(&job);
    let plan = result.unwrap();
    assert_eq!(plan.event, "plan");
    assert!(plan.burned.is_none());
    assert_eq!(plan.disc.free_bytes, u64::from(CD_R_BLOCKS) * BLOCK as u64);
    assert_eq!(phases, [Phase::Source]);
    assert!(plan.tray.is_none());
    assert!(bench.run(&bench.job()).0.is_ok());
}

fn shown_as(erase: bool, phases: &[bonk_optical::Phase]) -> Vec<(Phase, u64, Option<u64>)> {
    let mut seen = Vec::new();
    let mut record = |p: &Progress| {
        seen.push((p.phase, p.bytes_done, p.bytes_total));
        Control::Continue
    };
    let mut report = disc::shown(1000, erase, &mut record);
    for phase in phases {
        report(*phase);
    }
    drop(report);
    seen
}

#[test]
fn a_wait_shows_the_share_the_drive_gives_and_no_total_without_one() {
    use bonk_optical::Phase::{Closing, Erasing, Preparing};
    let half = Some(0x8000);
    assert_eq!(
        shown_as(
            false,
            &[
                Preparing,
                Closing { progress: None },
                Closing { progress: half }
            ]
        ),
        [
            (Phase::Write, 0, Some(1000)),
            (Phase::Close, 0, None),
            (Phase::Close, 500, Some(1000))
        ]
    );
    assert_eq!(
        shown_as(
            true,
            &[
                Preparing,
                Erasing { progress: None },
                Erasing { progress: half }
            ]
        ),
        [
            (Phase::Erase, 0, None),
            (Phase::Erase, 0, None),
            (Phase::Erase, 500, Some(1000))
        ]
    );
}

#[test]
fn a_rewritable_disc_holding_data_is_burned_only_with_erase() {
    let sim = Sim::blank(CD_RW, CD_R_BLOCKS).closed();
    let bench = Bench::new(sim, "rewritable", &image(5000));
    let error = bench.run(&bench.job()).0.err().unwrap();
    assert_eq!(error.code, Code::DiscRefused);
    assert!(
        error
            .message
            .ends_with("add --erase to erase it before the burn")
    );
    assert_eq!(*bench.opened.borrow(), [Access::ReadOnly]);

    let erasing = BurnJob {
        erase: true,
        ..bench.job()
    };
    let plan = BurnJob {
        dry_run: true,
        yes: false,
        ..erasing.clone()
    };
    let planned = bench.run(&plan).0.unwrap();
    assert!(planned.disc.erase);
    assert!(!planned.disc.write_once);
    assert_eq!(
        planned.disc.free_bytes,
        u64::from(CD_R_BLOCKS) * BLOCK as u64
    );
    assert_eq!(code(bench.run(&bench.job()).0), Some(Code::DiscRefused));

    let (result, phases) = bench.run(&erasing);
    let done = result.unwrap();
    assert!(done.disc.erase);
    assert_eq!(done.burned.map(|b| (b.start_block, b.blocks)), Some((0, 3)));
    assert!(done.verified);
    assert_eq!(
        phases,
        [
            Phase::Source,
            Phase::Erase,
            Phase::Write,
            Phase::Close,
            Phase::Verify
        ]
    );
}

#[test]
fn the_room_of_a_drive_is_its_disc_or_the_largest_disc_it_records() {
    let cd = u64::from(CD_R_BLOCKS) * BLOCK as u64;
    let blank = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "room-blank", &[]);
    assert_eq!(disc_room(DRIVE_ID, &blank.optical()).unwrap(), Some(cd));
    let rewritable = Bench::new(Sim::blank(CD_RW, CD_R_BLOCKS).closed(), "room-rw", &[]);
    assert_eq!(
        disc_room(DRIVE_ID, &rewritable.optical()).unwrap(),
        Some(cd)
    );

    let closed = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS).closed(), "room-closed", &[]);
    assert_eq!(disc_room(DRIVE_ID, &closed.optical()).unwrap(), None);
    let recording = Optical {
        drives: Box::new(|| {
            Ok(vec![Drive {
                records: bonk_optical::KINDS
                    .iter()
                    .filter(|kind| [0x09, 0x11].contains(&kind.mmc))
                    .collect(),
                ..drive()
            }])
        }),
        ..closed.optical()
    };
    let dvd = u64::from(bonk_optical::Family::Dvd.largest_blocks()) * BLOCK as u64;
    assert_eq!(disc_room(DRIVE_ID, &recording).unwrap(), Some(dvd));
    let unknown = disc_room("usb-a", &blank.optical()).err().unwrap();
    assert_eq!(unknown.code, Code::DiskNotFound);
}

#[test]
fn a_listed_drive_holds_the_capacity_of_its_disc_or_of_the_largest_it_records() {
    let kinds = |codes: &[u16]| {
        bonk_optical::KINDS
            .iter()
            .filter(|kind| codes.contains(&kind.mmc))
            .collect::<Vec<_>>()
    };
    let bytes = |family: bonk_optical::Family| u64::from(family.largest_blocks()) * BLOCK as u64;
    let inserted = |code: u16| {
        Some(bonk_optical::Disc {
            kind: kinds(&[code]).first().copied(),
            state: None,
        })
    };
    let listed = |drive: Drive| {
        let optical = Optical {
            drives: Box::new(move || Ok(vec![drive.clone()])),
            ..Optical::default()
        };
        optical_drives(&optical).unwrap()[0].capacity_bytes
    };
    let burner = Drive {
        records: kinds(&[0x09, 0x11, 0x15]),
        ..drive()
    };
    assert_eq!(
        listed(burner.clone()),
        Some(bytes(bonk_optical::Family::DvdDualLayer))
    );
    let with_a_cd = Drive {
        disc: inserted(CD_RW),
        ..burner.clone()
    };
    assert_eq!(listed(with_a_cd), Some(bytes(bonk_optical::Family::Cd)));
    let with_a_pressed_dvd = Drive {
        disc: inserted(0x10),
        ..burner
    };
    assert_eq!(
        listed(with_a_pressed_dvd),
        Some(bytes(bonk_optical::Family::DvdDualLayer))
    );
    assert_eq!(listed(drive()), None);
}

#[test]
fn a_disc_is_asked_whether_it_takes_an_image_before_the_image_exists() {
    let blank = Bench::new(Sim::blank(CD_R, 10), "takes", &[]);
    let fits = 10 * BLOCK as u64;
    assert!(disc_takes(DRIVE_ID, fits, false, &blank.optical()).is_ok());
    let too_large = disc_takes(DRIVE_ID, fits + 1, false, &blank.optical());
    assert_eq!(too_large.err().map(|e| e.code), Some(Code::SourceTooLarge));
    let written = Bench::new(Sim::blank(CD_RW, 10).closed(), "takes-rw", &[]);
    let refused = disc_takes(DRIVE_ID, fits, false, &written.optical());
    assert_eq!(refused.err().map(|e| e.code), Some(Code::DiscRefused));
    assert!(disc_takes(DRIVE_ID, fits, true, &written.optical()).is_ok());
    let unknown = disc_takes("usb-a", fits, false, &blank.optical());
    assert_eq!(unknown.err().map(|e| e.code), Some(Code::DiskNotFound));
    assert_eq!(*blank.opened.borrow(), [Access::ReadOnly; 2]);
}

#[test]
fn erase_leaves_a_blank_disc_as_it_is() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "erase-blank", &image(BLOCK));
    let job = BurnJob {
        erase: true,
        ..bench.job()
    };
    let (result, phases) = bench.run(&job);
    assert!(!result.unwrap().disc.erase);
    assert!(!phases.contains(&Phase::Erase));
}

#[test]
fn a_tray_the_drive_cannot_pull_back_is_left_out() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS).loading(POP_UP, true);
    let bench = Bench::new(sim, "pop-up", &image(BLOCK));
    let done = bench.run(&bench.job()).0.unwrap();
    assert!(matches!(done.tray, Some(Tray::Ejected)));
    assert!(bench.sim.lock().unwrap().is_open());
}

#[test]
fn discs_that_cannot_take_the_image_are_refused() {
    let closed = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS).closed(), "closed", &image(10));
    assert_eq!(code(closed.run(&closed.job()).0), Some(Code::DiscRefused));
    let empty = Bench::new(Sim::blank(0, 0), "empty", &image(10));
    assert_eq!(code(empty.run(&empty.job()).0), Some(Code::DiscRefused));
    let small = Bench::new(Sim::blank(CD_R, 2), "small", &image(2 * BLOCK + 1));
    assert_eq!(code(small.run(&small.job()).0), Some(Code::SourceTooLarge));
}

#[test]
fn a_disc_read_back_wrong_fails_the_verification() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS).corrupting_reads();
    let bench = Bench::new(sim, "corrupt", &image(4 * BLOCK));
    assert_eq!(code(bench.run(&bench.job()).0), Some(Code::VerifyMismatch));
    let unchecked = Bench::new(
        Sim::blank(CD_R, CD_R_BLOCKS).corrupting_reads(),
        "unchecked",
        &image(BLOCK),
    );
    let job = BurnJob {
        verify: false,
        ..unchecked.job()
    };
    assert!(!unchecked.run(&job).0.unwrap().verified);
}

#[test]
fn nothing_opens_the_drive_without_yes_or_with_a_wrong_hash() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "refused", &image(BLOCK));
    let unconfirmed = BurnJob {
        yes: false,
        ..bench.job()
    };
    assert_eq!(
        code(bench.run(&unconfirmed).0),
        Some(Code::ConfirmationRequired)
    );
    let wrong = BurnJob {
        expected_sha256: Some("0".repeat(64)),
        ..bench.job()
    };
    assert_eq!(code(bench.run(&wrong).0), Some(Code::SourceHashMismatch));
    let cancelled = Io {
        cancelled: Box::new(|| true),
        ..bench.io()
    };
    assert_eq!(
        code(bench.run_with(&bench.job(), &cancelled).0),
        Some(Code::Cancelled)
    );
    assert!(bench.opened.borrow().is_empty());
}

#[test]
fn an_unknown_drive_names_the_detected_ones() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "unknown", &image(BLOCK));
    let job = BurnJob {
        drive: "/dev/sr0".to_owned(),
        ..bench.job()
    };
    let error = bench.run(&job).0.err().unwrap();
    assert_eq!(error.code, Code::DiskNotFound);
    assert!(error.message.contains(DRIVE_ID), "{}", error.message);
}

fn unmounting(bench: &Bench, seen: Rc<RefCell<Vec<Vec<String>>>>) -> Io {
    Io {
        unmount: Box::new(move |disk, _| {
            let mounts = bonk_hal::mount_points(disk);
            seen.borrow_mut().push(mounts.clone());
            Ok(mounts)
        }),
        ..bench.io()
    }
}

#[test]
fn a_plan_reads_the_drive_without_unmounting_or_blocking_sleep() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS);
    let bench = Bench::new(sim, "plan-mounted", &image(BLOCK)).mounted(&["/media/u/DISC"]);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let job = BurnJob {
        dry_run: true,
        yes: false,
        ..bench.job()
    };
    let plan = bench
        .run_with(&job, &unmounting(&bench, Rc::clone(&seen)))
        .0
        .unwrap();
    assert!(plan.disc.write_once);
    assert!(plan.unmounted.is_empty());
    assert_eq!(*bench.opened.borrow(), [Access::ReadOnly]);
    assert!(seen.borrow().is_empty());
    assert!(bench.awake.borrow().is_empty());
}

#[test]
fn a_burn_unmounts_the_disc_and_blocks_sleep_while_it_runs() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS);
    let bench = Bench::new(sim, "mounted", &image(BLOCK)).mounted(&["/media/u/DISC"]);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let done = bench
        .run_with(&bench.job(), &unmounting(&bench, Rc::clone(&seen)))
        .0
        .unwrap();
    assert_eq!(done.unmounted, ["/media/u/DISC"]);
    assert_eq!(*seen.borrow(), [["/media/u/DISC"]]);
    assert_eq!(
        *bench.opened.borrow(),
        [Access::ReadOnly, Access::ReadWrite]
    );
    assert_eq!(*bench.awake.borrow(), ["Burning a disc"]);
    assert!(done.sleep_blocked);
}

#[test]
fn a_disc_mounted_by_the_system_is_left_mounted() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS);
    let bench = Bench::new(sim, "system-mount", &image(BLOCK)).mounted(&["/run/live/medium"]);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let error = bench
        .run_with(&bench.job(), &unmounting(&bench, Rc::clone(&seen)))
        .0
        .err()
        .unwrap();
    assert_eq!(error.code, Code::TargetRefused);
    assert!(
        error.message.contains("/run/live/medium"),
        "{}",
        error.message
    );
    assert!(seen.borrow().is_empty());
    assert_eq!(*bench.opened.borrow(), [Access::ReadOnly]);
}

#[test]
fn a_disc_that_stays_mounted_is_not_burned() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "busy", &image(BLOCK))
        .mounted(&["/media/u/DISC"]);
    let busy = Io {
        unmount: Box::new(|_, _| Err(OpenTargetError::Unmount("target is busy".to_owned()))),
        ..bench.io()
    };
    assert_eq!(
        code(bench.run_with(&bench.job(), &busy).0),
        Some(Code::UnmountFailed)
    );
    assert_eq!(*bench.opened.borrow(), [Access::ReadOnly]);
}

#[test]
fn a_burn_waiting_for_its_confirmation_says_a_write_once_disc_is_lost_if_interrupted() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "warned", &image(BLOCK));
    let job = BurnJob {
        yes: false,
        ..bench.job()
    };
    let error = bench.run(&job).0.err().unwrap();
    assert_eq!(error.code, Code::ConfirmationRequired);
    assert!(
        error
            .message
            .ends_with("; an interrupted burn leaves a write-once disc unusable"),
        "{}",
        error.message
    );
}
