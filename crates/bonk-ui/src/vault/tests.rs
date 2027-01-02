// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used, clippy::panic)]

use super::*;
use crate::event::VaultDone;
use crate::event::parse_line;
use crate::model::{WRITE_DELAY, WriteState};

fn model_on(disk: &str) -> Model {
    Model {
        disks: vec![bonk_hal::Disk {
            id: disk.to_owned(),
            path: "/dev/sdb".to_owned(),
            model: "Test key".to_owned(),
            serial: None,
            size_bytes: 16_000_000_000,
            bus: bonk_hal::Bus::Usb,
            kind: bonk_hal::DiskKind::Physical,
            removable_flag: true,
            logical_block_size: None,
            location: None,
            fs_type: None,
            holders: Vec::new(),
            partitions: Vec::new(),
        }],
        selected: Some(disk.to_owned()),
        ..Model::default()
    }
}

fn finish(model: &mut Model, line: &str) {
    let event = parse_line(line).expect("line parsed");
    let _ = model.apply_vault(VaultMessage::Event(event));
}

#[test]
fn disk_without_a_vault_is_prepared_in_two_steps() {
    let mut model = model_on("usb-a");
    let effects = model.apply_vault(VaultMessage::Open);
    assert_eq!(
        effects,
        [Effect::RunVault(
            ["vault", "list", "usb-a", "--progress", "json"]
                .map(str::to_owned)
                .to_vec()
        )]
    );
    finish(
        &mut model,
        r#"{"event":"error","code":"E7003","message":"no Bonk vault on this disk"}"#,
    );
    assert!(matches!(model.vault, VaultState::NotVault { .. }));
    assert!(model.apply_vault(VaultMessage::Confirm).is_empty());
    let _ = model.apply_vault(VaultMessage::Prepare);
    assert_eq!(
        model.vault_equivalent().as_deref(),
        Some("bonk vault init usb-a --yes")
    );
    assert_eq!(model.apply_vault(VaultMessage::Confirm), [], "too early");
    if let VaultState::Confirming { asked, .. } = &mut model.vault {
        *asked -= WRITE_DELAY;
    }
    let effects = model.apply_vault(VaultMessage::Confirm);
    assert!(matches!(&effects[..], [Effect::RunVault(args)] if args[1] == "init"));
    let ended = parse_line(r#"{"event":"result","vault_label":"BonkVault","verified":true}"#);
    let effects = model.apply_vault(VaultMessage::Event(ended.expect("line parsed")));
    assert!(effects.contains(&Effect::Enumerate), "{effects:?}");
    assert!(matches!(
        model.vault,
        VaultState::Finished {
            outcome: Outcome::Vault(VaultDone::Prepared),
            ..
        }
    ));
}

#[test]
fn offline_neither_prepares_nor_updates_grub() {
    let mut model = Model {
        offline: true,
        ..model_on("usb-a")
    };
    model.vault = VaultState::NotVault {
        disk_id: "usb-a".to_owned(),
    };
    assert!(model.apply_vault(VaultMessage::Prepare).is_empty());
    assert!(matches!(model.vault, VaultState::NotVault { .. }));
    model.vault = VaultState::Confirming {
        disk_id: "usb-a".to_owned(),
        action: VaultAction::Prepare,
        iso: None,
        asked: Instant::now() - WRITE_DELAY,
    };
    assert!(model.apply_vault(VaultMessage::Confirm).is_empty());
    model.vault = VaultState::Ready {
        disk_id: "usb-a".to_owned(),
        images: Vec::new(),
    };
    assert!(model.apply_vault(VaultMessage::Update).is_empty());
    let _ = model.apply_vault(VaultMessage::Browse);
    let effects = model.apply_vault(VaultMessage::Picked(Some(PathBuf::from("/isos/arch.iso"))));
    assert!(matches!(&effects[..], [Effect::RunVault(args)] if args[1] == "add"));
}

#[test]
fn vault_lists_its_isos_then_adds_one() {
    let mut model = model_on("usb-a");
    let _ = model.apply_vault(VaultMessage::Open);
    finish(
        &mut model,
        r#"{"event":"result","images":[{"path":"debian-live.iso","size_bytes":1500000000}]}"#,
    );
    let VaultState::Ready { images, .. } = &model.vault else {
        panic!("listed vault expected: {:?}", model.vault);
    };
    assert_eq!(images, &[("debian-live.iso".to_owned(), 1_500_000_000)]);
    assert_eq!(
        model.apply_vault(VaultMessage::Browse),
        [Effect::PickVaultIso]
    );
    let effects = model.apply_vault(VaultMessage::Picked(Some(PathBuf::from("/isos/arch.iso"))));
    assert!(
        matches!(&effects[..], [Effect::RunVault(args)] if args[1] == "add" && args[3] == "/isos/arch.iso")
    );
    let _ = model.apply_vault(VaultMessage::Event(Event::Started(42)));
    let _ = model.apply_vault(VaultMessage::Event(Event::Progress {
        phase: Phase::Write,
        done: 1 << 20,
        total: Some(4 << 20),
        rate: 2_000_000.0,
        copy: None,
    }));
    assert!(
        matches!(model.vault, VaultState::Busy { rate, .. } if (rate - 2_000_000.0).abs() < f64::EPSILON)
    );
    assert_eq!(
        model.apply_vault(VaultMessage::Cancel),
        [Effect::CancelWrite(42)]
    );
    finish(
        &mut model,
        r#"{"event":"result","name":"arch.iso","size_bytes":1300000000,"family":"arch","verified":true}"#,
    );
    assert!(matches!(
        &model.vault,
        VaultState::Finished { outcome: Outcome::Vault(VaultDone::Added { name, .. }), .. } if name == "arch.iso"
    ));
}

#[test]
fn running_write_keeps_the_vault_closed() {
    let mut model = model_on("usb-a");
    model.write = WriteState::Running {
        disk_id: "usb-a".to_owned(),
        pid: None,
        phase: Phase::Write,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    };
    assert!(model.apply_vault(VaultMessage::Open).is_empty());
    assert!(matches!(model.vault, VaultState::Closed));
}

#[test]
fn update_read_from_its_result() {
    assert_eq!(
        parse_line(r#"{"event":"result","up_to_date":false,"updated":true,"verified":true}"#),
        Some(Event::Finished(Outcome::Vault(VaultDone::Updated {
            changed: true
        })))
    );
    assert!(matches!(
        parse_line(r#"{"event":"result","write":{"bytes":5},"verify":{}}"#),
        Some(Event::Finished(Outcome::Done { bytes: 5, .. }))
    ));
}
