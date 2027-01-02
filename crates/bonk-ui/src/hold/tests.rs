// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;
use bonk_hal::{Bus, Disk, DiskKind, Lang};

use super::*;
use crate::browse::{BrowseMessage, DownloadState};
use crate::model::Message;
use crate::vault::{VaultAction, VaultState};

const DISK: &str = "usb-a";

fn ready(image: &str, hash: &str) -> Model {
    let disk = Disk {
        id: DISK.to_owned(),
        path: "/dev/sdb".to_owned(),
        model: "Test key".to_owned(),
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
    let mut model = Model {
        lang: Lang::En,
        ..Model::default()
    };
    let _ = model.update(Message::Loaded(Ok(vec![disk])));
    let _ = model.update(Message::Select(DISK.to_owned()));
    let _ = model.update(Message::ImageInput(image.to_owned()));
    let _ = model.update(Message::HashInput(hash.to_owned()));
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen -= WRITE_DELAY;
    }
    model
}

fn busy_vault() -> VaultState {
    VaultState::Busy {
        disk_id: "usb-other".to_owned(),
        action: VaultAction::Add,
        pid: None,
        phase: None,
        done: 0,
        total: None,
        rate: 0.0,
    }
}

fn running_download() -> Option<DownloadState> {
    Some(DownloadState::Running {
        id: "debian-13".to_owned(),
        pid: None,
        step: None,
    })
}

fn held(mut model: Model, why: &str) {
    assert!(!model.write_ready(), "{why}");
    assert_eq!(model.write_refusal().as_deref(), Some(why));
    assert_eq!(model.update(Message::StartWrite), [], "{why}");
    model.lang = Lang::Fr;
    assert!(model.write_refusal().is_some_and(|line| line != why));
}

#[test]
fn a_held_write_says_why_and_starts_nothing() {
    let mut model = ready("/x.iso", "");
    model.vault = busy_vault();
    held(
        model,
        "A vault action is running: writing waits for it to end.",
    );
    let mut model = ready("/x.iso", "");
    (model.one_task, model.browse.download) = (true, running_download());
    held(
        model,
        "An image is downloading: writing waits for it to end.",
    );
    let mut model = ready("https://d/x.iso", " ");
    model.advanced = true;
    held(
        model,
        "A web address needs its SHA-256 hash, in the field above.",
    );
    held(
        ready("https://d/x.iso", " "),
        "A web address needs its SHA-256 hash, in the field behind \"Other image or options...\".",
    );
    let mut model = ready("https://d/x.iso", "ab");
    model.offline = true;
    held(model, "Offline mode: a web address is not downloaded.");
}

#[test]
fn a_write_waits_silently_for_its_image_and_its_delay() {
    let model = ready("", "");
    assert_eq!(model.write_hold(), Some(Hold::Image));
    let mut model = ready("/x.iso", "");
    let _ = model.update(Message::ImageInput("/y.iso".to_owned()));
    assert_eq!(model.write_hold(), Some(Hold::Delay));
    assert_eq!(model.write_refusal(), None);
}

#[test]
fn a_computer_writes_while_it_downloads() {
    let mut model = ready("/x.iso", "");
    model.browse.download = running_download();
    assert_eq!(model.update(Message::StartWrite).len(), 1);
    assert_eq!(model.write_hold(), Some(Hold::Hidden));
}

#[test]
fn a_held_download_says_why_and_starts_nothing() {
    let asked = || Message::Browse(BrowseMessage::Download("debian-13".to_owned()));
    let mut writing = ready("/x.iso", "");
    writing.one_task = true;
    writing.write = WriteState::Running {
        disk_id: DISK.to_owned(),
        pid: None,
        phase: Phase::Write,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    };
    let mut other = ready("", "");
    other.browse.download = running_download();
    let mut waiting = ready("", "");
    waiting.use_tor = true;
    for (mut model, why) in [
        (
            writing,
            "A drive is being written: the download waits for it to end.",
        ),
        (
            other,
            "An image is downloading: the next one waits for it to end.",
        ),
        (
            waiting,
            "Waiting for Tor: incognito keeps everything off the network until it answers.",
        ),
    ] {
        assert_eq!(model.download_refusal().as_deref(), Some(why));
        assert_eq!(model.update(asked()), [], "{why}");
    }
    assert_eq!(ready("", "").download_hold(), None);
}

#[test]
fn a_download_held_by_a_vault_says_whether_it_is_read_or_written() {
    for (action, why) in [
        (
            VaultAction::List,
            "A vault is being read: the download waits for it to end.",
        ),
        (
            VaultAction::Add,
            "A drive is being written: the download waits for it to end.",
        ),
    ] {
        let mut model = ready("", "");
        model.one_task = true;
        model.vault = busy_vault();
        if let VaultState::Busy { action: busy, .. } = &mut model.vault {
            *busy = action;
        }
        assert_eq!(model.download_refusal().as_deref(), Some(why));
        model.lang = Lang::Fr;
        assert!(model.download_refusal().is_some_and(|line| line != why));
    }
}

#[test]
fn a_vault_waiting_for_the_network_says_why() {
    let mut model = ready("", "");
    model.use_tor = true;
    for action in [VaultAction::Prepare, VaultAction::Add] {
        model.vault = VaultState::Confirming {
            disk_id: DISK.to_owned(),
            action,
            iso: None,
            asked: std::time::Instant::now() - WRITE_DELAY,
        };
        let allowed = model
            .vault_confirmation()
            .is_some_and(|asked| asked.allowed);
        assert_eq!(allowed, action == VaultAction::Add);
        assert_eq!(model.vault_note().is_some(), !allowed);
    }
}
