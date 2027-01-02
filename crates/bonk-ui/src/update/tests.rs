// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Instant;

use bonk_core::write::Phase;
use bonk_hal::{Bus, Disk, DiskKind, Lang, Partition};

use crate::browse::{BrowseMessage, DownloadState};
use crate::burn::BurnMessage;
use crate::event::{Event, Outcome};
use crate::hold::Hold;
use crate::model::{Effect, Effects, Message, Model, WRITE_DELAY, WriteState};
use crate::report::Report;
use crate::settings::SettingsMessage;
use crate::stop::Job;
use crate::vault::VaultMessage;

fn key(path: &str) -> Disk {
    Disk {
        id: "usb-twin".to_owned(),
        path: path.to_owned(),
        model: "Twin".to_owned(),
        serial: None,
        size_bytes: 16_000_000_000,
        bus: Bus::Usb,
        kind: DiskKind::Physical,
        removable_flag: true,
        logical_block_size: None,
        location: None,
        fs_type: None,
        holders: Vec::new(),
        partitions: vec![Partition {
            path: format!("{path}1"),
            label: Some("KEY".to_owned()),
            fs_type: Some("vfat".to_owned()),
            size_bytes: 15_000_000_000,
            mount_points: Vec::new(),
            holders: Vec::new(),
            is_system_volume: false,
            is_active_esp: false,
        }],
    }
}

fn internal(id: &str) -> Disk {
    Disk {
        id: id.to_owned(),
        bus: Bus::Sata,
        removable_flag: false,
        partitions: Vec::new(),
        ..key("/dev/sda")
    }
}

fn age(model: &mut Model) {
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen = Instant::now().checked_sub(WRITE_DELAY).unwrap_or(*chosen);
    }
}

fn ready(disks: Vec<Disk>, image: &str) -> Model {
    let mut model = Model {
        show_internal: true,
        ..Model::default()
    };
    let first = disks[0].id.clone();
    let _ = model.update(Message::Loaded(Ok(disks)));
    let _ = model.update(Message::Select(first));
    let _ = model.update(Message::ImageInput(image.to_owned()));
    age(&mut model);
    model
}

fn start(model: &mut Model) -> Effects {
    model.update(Message::StartWrite)
}

#[test]
fn a_swapped_disk_starts_the_delay_again() {
    let mut larger = key("/dev/sdb");
    larger.size_bytes *= 2;
    let mut other_content = key("/dev/sdb");
    other_content.partitions[0].label = Some("PHOTOS".to_owned());
    for swapped in [key("/dev/sdc"), larger, other_content] {
        let mut model = ready(vec![key("/dev/sdb")], "/x.iso");
        let _ = model.update(Message::Loaded(Ok(vec![swapped.clone()])));
        assert_eq!(start(&mut model), [], "{swapped:?}");
        let _ = model.update(Message::Loaded(Ok(vec![swapped])));
        age(&mut model);
        assert_eq!(start(&mut model).len(), 1);
    }
}

#[test]
fn a_disk_that_is_only_mounted_keeps_its_delay() {
    let mut model = ready(vec![key("/dev/sdb")], "/x.iso");
    let mut mounted = key("/dev/sdb");
    mounted.partitions[0].mount_points = vec!["/run/media/alice/KEY".to_owned()];
    let _ = model.update(Message::Loaded(Ok(vec![mounted])));
    assert_eq!(start(&mut model).len(), 1);
}

#[test]
fn the_warning_of_an_internal_disk_is_not_kept_for_another() {
    let disks = || vec![internal("ata-a"), internal("ata-b")];
    let mut model = ready(disks(), "/x.iso");
    assert_eq!(start(&mut model), []);
    assert!(model.internal_to_confirm().is_some());
    let _ = model.update(Message::Loaded(Ok(vec![internal("ata-b")])));
    let _ = model.update(Message::Select("ata-b".to_owned()));
    assert_eq!(
        model.internal_to_confirm().map(|disk| disk.id.as_str()),
        None
    );
    let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
    age(&mut model);
    assert_eq!(model.update(Message::ConfirmInternal), []);
}

#[test]
fn a_write_counts_as_leaving_only_while_it_downloads() {
    let offline = || Message::Settings(SettingsMessage::Offline(true));
    let progress = |phase| {
        Message::Write(Event::Progress {
            phase,
            done: 1,
            total: Some(2),
            rate: 1.0,
            copy: None,
        })
    };
    let mut model = ready(vec![key("/dev/sdb")], "/home/u/x.iso");
    assert_eq!(start(&mut model).len(), 1);
    let _ = model.update(offline());
    assert!(!model.going_offline(), "a local image uses no network");

    let mut model = ready(vec![key("/dev/sdb")], "https://d/x.iso");
    let _ = model.update(Message::HashInput("ab".repeat(32)));
    assert_eq!(start(&mut model).len(), 1);
    let _ = model.update(offline());
    assert!(model.going_offline());
    let _ = model.update(progress(Phase::Download));
    assert!(model.going_offline());
    let _ = model.update(progress(Phase::Write));
    assert!(!model.going_offline(), "the download is over");
}

#[test]
fn a_swapped_disk_takes_back_the_confirmation_of_its_vault() {
    let mut model = ready(vec![key("/dev/sdb")], "");
    let _ = model.update(Message::Vault(VaultMessage::Open));
    vault_answer(&mut model, NO_VAULT);
    let _ = model.update(Message::Vault(VaultMessage::Prepare));
    let _ = model.update(Message::Loaded(Ok(vec![key("/dev/sdb")])));
    assert!(model.vault_confirmation().is_some(), "the same disk");
    let _ = model.update(Message::Loaded(Ok(vec![key("/dev/sdc")])));
    assert_eq!(model.update(Message::Vault(VaultMessage::Confirm)), []);
}

fn started(pid: u32) -> Event {
    Event::Started(pid)
}

#[test]
fn a_write_cancelled_before_its_process_is_known_is_stopped_once_it_is() {
    let mut model = ready(vec![key("/dev/sdb")], "/x.iso");
    let _ = start(&mut model);
    assert_eq!(model.update(Message::CancelWrite), []);
    assert_eq!(
        model.update(Message::Write(started(7))),
        [Effect::CancelWrite(7)]
    );
    assert_eq!(model.update(Message::CancelWrite), [], "asked once");
}

fn failed(code: Option<&str>, message: &str) -> Message {
    Message::Write(Event::Finished(Outcome::Failed {
        code: code.map(str::to_owned),
        message: message.to_owned(),
    }))
}

fn killed() -> Message {
    failed(Some("E4001"), "the write process stopped (signal: 15)")
}

fn result(model: &Model) -> (String, Option<String>) {
    let WriteState::Finished { outcome, .. } = &model.write else {
        return (String::new(), None);
    };
    let report = Report::of_write(Lang::En, outcome, &model.writing);
    (report.title, report.state)
}

#[test]
fn a_write_stopped_before_its_process_could_listen_says_stopped_and_unchanged() {
    let mut model = ready(vec![key("/dev/sdb")], "/x.iso");
    let _ = start(&mut model);
    let _ = model.update(Message::Write(started(7)));
    let _ = model.update(Message::CancelWrite);
    let _ = model.update(killed());
    assert_eq!(
        result(&model),
        (
            "STOPPED at your request.".to_owned(),
            Some("The drive was not changed.".to_owned())
        )
    );
}

#[test]
fn a_write_killed_later_or_without_a_stop_stays_a_failure() {
    let incomplete = |model: &Model| {
        let (title, state) = result(model);
        title.starts_with("FAILED") && state.is_some_and(|state| state.contains("incomplete"))
    };
    let mut unasked = ready(vec![key("/dev/sdb")], "/x.iso");
    let _ = start(&mut unasked);
    let _ = unasked.update(Message::Write(started(7)));
    let _ = unasked.update(killed());
    assert!(incomplete(&unasked), "{:?}", result(&unasked));

    let mut later = ready(vec![key("/dev/sdb")], "/x.iso");
    let _ = start(&mut later);
    let _ = later.update(Message::Write(started(7)));
    let _ = later.update(Message::Write(Event::Progress {
        phase: Phase::Authorize,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    }));
    let _ = later.update(Message::CancelWrite);
    let _ = later.update(killed());
    assert!(incomplete(&later), "{:?}", result(&later));
}

#[test]
fn a_stop_ends_with_its_write_and_with_its_download() {
    let mut model = ready(vec![key("/dev/sdb")], "/x.iso");
    let _ = start(&mut model);
    let _ = model.update(Message::Write(started(7)));
    let _ = model.update(Message::CancelWrite);
    assert!(model.stopping(Job::Write));
    let _ = model.update(failed(Some("E4003"), "cancelled"));
    assert!(!model.stopping(Job::Write));

    let downloading = || {
        Some(DownloadState::Running {
            id: "debian-13".to_owned(),
            pid: Some(9),
            step: None,
        })
    };
    model.browse.download = downloading();
    let _ = model.update(Message::Browse(BrowseMessage::CancelDownload));
    assert!(model.stopping(Job::Download));
    let ended = Event::Finished(Outcome::Failed {
        code: None,
        message: "cancelled".to_owned(),
    });
    let _ = model.update(Message::Browse(BrowseMessage::DownloadEvent(ended)));
    assert!(!model.stopping(Job::Download));
    model.browse.download = downloading();
    model.lang = Lang::En;
    assert_eq!(model.cancel_label(Job::Download), "Cancel");
}

fn burner() -> bonk_ops::job::DriveInfo {
    bonk_ops::job::DriveInfo {
        id: "usb-burner".to_owned(),
        path: "/dev/sr0".to_owned(),
        model: "DVDRAM".to_owned(),
        bus: Bus::Usb,
        families: vec!["CD"],
        records: vec!["CD-R"],
        disc: None,
        capacity_bytes: None,
        mount_points: Vec::new(),
    }
}

#[test]
fn a_write_knows_whether_it_burns_and_whether_it_only_tests() {
    let begun = |target: &str, test: bool| {
        let mut model = ready(vec![key("/dev/sdb")], "/x.iso");
        let drives = vec![burner()];
        let _ = model.update(Message::Burn(BurnMessage::Drives(Ok(drives))));
        if target == "usb-burner" {
            let _ = model.update(Message::Select(target.to_owned()));
        }
        let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
        let _ = model.update(Message::Burn(BurnMessage::ToggleTest(test)));
        age(&mut model);
        assert_eq!(start(&mut model).len(), 1, "{target}");
        (model.writing.burn, model.writing.test)
    };
    assert_eq!(begun("usb-twin", false), (false, false));
    assert_eq!(begun("usb-twin", true), (false, false));
    assert_eq!(begun("usb-burner", false), (true, false));
    assert_eq!(begun("usb-burner", true), (true, true));
}

fn other(path: &str) -> Disk {
    Disk {
        id: "usb-other".to_owned(),
        ..key(path)
    }
}

#[test]
fn a_chosen_disk_that_leaves_is_never_replaced_by_another() {
    let opened = || Model {
        auto_select: true,
        ..Model::default()
    };
    let both = || Message::Loaded(Ok(vec![key("/dev/sdb"), other("/dev/sdc")]));
    let left = || Message::Loaded(Ok(vec![other("/dev/sdc")]));
    let mut model = opened();
    let _ = model.update(both());
    let _ = model.update(Message::Select("usb-twin".to_owned()));
    for _ in 0..2 {
        let _ = model.update(left());
        assert_eq!(model.selected, None);
    }

    let mut model = opened();
    let _ = model.update(both());
    let _ = model.update(Message::Select("usb-twin".to_owned()));
    let _ = model.update(Message::Loaded(Err("udev is gone".to_owned())));
    let _ = model.update(left());
    assert_eq!(model.selected, None, "after a detection that failed");

    let mut model = opened();
    let _ = model.update(Message::Loaded(Ok(Vec::new())));
    let _ = model.update(Message::Loaded(Ok(vec![key("/dev/sdb")])));
    assert_eq!(model.selected.as_deref(), Some("usb-twin"));
}

fn vault_answer(model: &mut Model, line: &str) {
    if let Some(event) = crate::event::parse_line(line) {
        let _ = model.update(Message::Vault(VaultMessage::Event(event)));
    }
}

const NO_VAULT: &str = r#"{"event":"error","code":"E7003","message":"no vault"}"#;
const LISTED: &str = r#"{"event":"result","images":[]}"#;

#[test]
fn a_swapped_disk_closes_the_vault_read_on_the_other() {
    for answer in [NO_VAULT, LISTED] {
        let mut model = ready(vec![key("/dev/sdb")], "");
        let _ = model.update(Message::Vault(VaultMessage::Open));
        vault_answer(&mut model, answer);
        let _ = model.update(Message::Loaded(Ok(vec![key("/dev/sdb")])));
        assert!(model.vault.disk_id().is_some(), "the same disk");
        let _ = model.update(Message::Loaded(Ok(vec![key("/dev/sdc")])));
        assert_eq!(model.vault.disk_id(), None, "{answer}");

        let _ = model.update(Message::Vault(VaultMessage::Open));
        let _ = model.update(Message::Loaded(Ok(vec![key("/dev/sdd")])));
        assert!(model.vault.is_busy(), "the read goes to its end");
        vault_answer(&mut model, answer);
        assert_eq!(model.vault.disk_id(), None, "{answer}");
    }
}

#[test]
fn what_comes_or_goes_above_the_button_starts_the_delay_again() {
    let mine = || vec![key("/dev/sdb")];
    let with_another = || vec![key("/dev/sdb"), other("/dev/sdc")];
    for (before, after) in [(mine(), with_another()), (with_another(), mine())] {
        let mut model = ready(before, "/x.iso");
        assert_eq!(model.write_hold(), None);
        let _ = model.update(Message::Loaded(Ok(after.clone())));
        assert_eq!(model.write_hold(), Some(Hold::Delay));
        age(&mut model);
        let _ = model.update(Message::Loaded(Ok(after)));
        assert_eq!(model.write_hold(), None, "the same disks");
    }
}

#[test]
fn a_catalog_out_of_reach_lets_a_local_image_be_written() {
    let mut model = ready(vec![key("/dev/sdb")], "/x.iso");
    let _ = model.update(Message::CatalogLoaded(Err("offline".to_owned())));
    assert!(model.advanced, "the field of the image is shown once");
    model.advanced = false;
    let _ = model.update(Message::RequestImage("debian-13".to_owned()));
    let _ = model.update(Message::CatalogLoaded(Err("offline".to_owned())));
    assert!(!model.advanced, "closed by the person, it stays closed");
    age(&mut model);
    let mut reads = 0;
    for _ in 0..20 {
        reads += model
            .update(Message::Loaded(Ok(vec![key("/dev/sdb")])))
            .len();
        assert_eq!(model.write_hold(), None);
    }
    assert_eq!(reads, 0, "each failure is followed by a wait");
    let _ = model.update(Message::Settings(SettingsMessage::Offline(true)));
    let back = model.update(Message::Settings(SettingsMessage::Offline(false)));
    let read = |effect: &Effect| matches!(effect, Effect::LoadCatalog { .. });
    assert!(back.iter().any(read), "online again, it is read at once");
}

#[test]
fn a_swapped_internal_disk_closes_its_warning() {
    let mut model = ready(vec![internal("ata-a")], "/x.iso");
    assert_eq!(start(&mut model), []);
    assert!(model.internal_to_confirm().is_some());
    let mut larger = internal("ata-a");
    larger.size_bytes *= 2;
    let _ = model.update(Message::Loaded(Ok(vec![larger])));
    assert!(model.internal_to_confirm().is_none());
    age(&mut model);
    assert_eq!(model.update(Message::ConfirmInternal), []);
}

#[test]
fn the_image_of_a_vault_goes_to_that_vault_or_nowhere() {
    let picked = || Message::Vault(VaultMessage::Picked(Some("/isos/arch.iso".into())));
    let opened = |model: &mut Model, disk: &str| {
        let _ = model.update(Message::Select(disk.to_owned()));
        let _ = model.update(Message::Vault(VaultMessage::Open));
        vault_answer(model, LISTED);
    };
    let two = || ready(vec![other("/dev/sdb"), key("/dev/sdc")], "");
    let mut model = two();
    opened(&mut model, "usb-twin");
    let asked = model.update(Message::Vault(VaultMessage::Browse));
    assert_eq!(asked, [crate::model::Effect::PickVaultIso]);
    opened(&mut model, "usb-other");
    assert_eq!(model.update(picked()), []);

    let mut model = ready(vec![key("/dev/sdb")], "");
    let _ = model.update(Message::Vault(VaultMessage::Open));
    vault_answer(&mut model, LISTED);
    let _ = model.update(Message::Vault(VaultMessage::Browse));
    let _ = model.update(Message::Loaded(Ok(vec![key("/dev/sdc")])));
    let _ = model.update(Message::Vault(VaultMessage::Open));
    vault_answer(&mut model, LISTED);
    assert_eq!(model.update(picked()), [], "the vault of its twin");

    let mut model = two();
    opened(&mut model, "usb-twin");
    assert_eq!(model.update(picked()), [], "asked for by no vault");
    let _ = model.update(Message::Vault(VaultMessage::Browse));
    assert_eq!(model.update(picked()).len(), 1);
    assert!(model.vault.is_busy());
}
