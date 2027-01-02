// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::view::seconds_left;
use bonk_hal::{Bus, DiskKind, Partition};
use iced::keyboard::{self, Key, key::Named};
use iced_test::Simulator;

use super::navigation::*;
use std::time::Instant;

use bonk_hal::Disk;
use bonk_ui::model::ui_event;

use super::*;

mod arrival;
mod burn;
mod burning;
mod closing;
mod commands;
mod desk;
mod dialogs;
mod fields;
mod keys;
mod languages;
mod layout;
mod library;
mod link;
mod menu;
mod narrow;
mod panel;
mod presses;
mod rendering;
mod result;
mod session;
mod stops;
mod target;
mod walks;

use keys::*;
use library::*;
use panel::*;
use rendering::*;

fn partition(path: &str, mounts: &[&str], system: bool) -> Partition {
    Partition {
        path: path.to_owned(),
        label: Some("KEY".to_owned()),
        fs_type: Some("vfat".to_owned()),
        size_bytes: 15_000_000_000,
        mount_points: mounts.iter().map(|m| (*m).to_owned()).collect(),
        holders: vec![],
        is_system_volume: system,
        is_active_esp: false,
    }
}

fn disk(id: &str, path: &str, model: &str, bus: Bus, partitions: Vec<Partition>) -> Disk {
    Disk {
        id: id.to_owned(),
        path: path.to_owned(),
        model: model.to_owned(),
        serial: Some("4C530001".to_owned()),
        size_bytes: 16_008_609_792,
        bus,
        kind: DiskKind::Physical,
        removable_flag: true,
        logical_block_size: None,
        location: None,
        fs_type: None,
        holders: vec![],
        partitions,
    }
}

fn sample() -> Vec<Disk> {
    vec![
        disk(
            "nvme-system",
            "/dev/nvme0n1",
            "System disk",
            Bus::Nvme,
            vec![partition("/dev/nvme0n1p2", &["/"], true)],
        ),
        disk(
            "usb-key",
            "/dev/sdb",
            "Test key",
            Bus::Usb,
            vec![partition("/dev/sdb1", &["/run/media/alice/KEY"], false)],
        ),
        disk(
            "sata-free",
            "/dev/sda",
            "Free internal disk",
            Bus::Sata,
            vec![],
        ),
    ]
}

fn loaded(disks: Vec<Disk>) -> App {
    let mut app = App::default();
    let _ = app.update(Message::Loaded(Ok(disks)));
    app
}

fn visible_ids(app: &App) -> Vec<&str> {
    app.entries().iter().map(|(d, _)| d.id.as_str()).collect()
}

#[test]
fn by_default_only_offered_disks_show() {
    assert_eq!(visible_ids(&loaded(sample())), ["usb-key"]);
}

#[test]
fn checkboxes_change_the_view_without_a_new_enumeration() {
    let mut app = loaded(sample());
    let _ = app.update(Message::ToggleAll(true));
    assert_eq!(visible_ids(&app), ["nvme-system", "usb-key", "sata-free"]);
    let _ = app.update(Message::ToggleAll(false));
    let _ = app.update(Message::ToggleInternal(true));
    assert_eq!(visible_ids(&app), ["usb-key", "sata-free"]);
    assert!(!app.loading);
}

#[test]
fn system_disk_is_never_shown_as_offered() {
    let mut app = loaded(sample());
    for message in [
        Message::ToggleAll(true),
        Message::ToggleInternal(true),
        Message::ToggleVirtual(true),
    ] {
        let _ = app.update(message);
    }
    let entries = app.entries();
    let system = entries.iter().find(|(d, _)| d.id == "nvme-system");
    assert!(system.is_some_and(|(_, verdict)| !verdict.is_writable()));
}

#[test]
fn selection_toggles_and_disappears_with_the_disk() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert_eq!(app.selected.as_deref(), Some("usb-key"));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert_eq!(app.selected, None);
    let _ = app.update(Message::Select("usb-key".to_owned()));
    let _ = app.update(Message::Loaded(Ok(vec![])));
    assert_eq!(app.selected, None);
}

#[test]
fn one_enumeration_at_a_time() {
    let mut app = App::default();
    let _ = app.update(Message::Tick);
    assert!(app.loading);
    let _ = app.update(Message::Tick);
    assert!(app.loading);
    let _ = app.update(Message::Loaded(Ok(vec![])));
    assert!(!app.loading);
}

#[test]
fn failure_empties_the_list_instead_of_keeping_it() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Select("usb-key".to_owned()));
    let _ = app.update(Message::Loaded(Err("udev database not found".to_owned())));
    assert!(app.disks.is_empty());
    assert_eq!(app.selected, None);
    assert_eq!(app.error.as_deref(), Some("udev database not found"));
    let _ = app.update(Message::Loaded(Ok(sample())));
    assert_eq!(app.error, None);
}
