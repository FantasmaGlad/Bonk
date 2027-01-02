// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ops::job::Optical;
use bonk_optical::sim::{BulkSim, Sim};

use super::*;
use crate::burner::{Options, Request, burn};

const CD_R: u16 = 0x09;
const DEVICE: &str = "/dev/bus/usb/001/004";
const BURNER: &str = "usb-001-004";

#[test]
fn a_test_burn_ends_on_the_screen_as_nothing_written() -> Result<(), Box<dyn std::error::Error>> {
    let image = std::env::temp_dir().join(format!("bonk-app-trial-{}", std::process::id()));
    std::fs::write(&image, vec![7_u8; 5000])?;
    let plugged = super::burn::chosen();
    lock(&MODEL).burn.drives.clone_from(&plugged.burn.drives);
    let sim = BulkSim::new(Sim::blank(CD_R, 1000));
    let opened = sim.clone();
    let optical = Optical::usb(
        move || Ok(opened.clone()),
        BURNER.to_owned(),
        DEVICE.to_owned(),
    );
    let request = Request {
        drive_id: BURNER,
        device: DEVICE,
        serial: "",
        source: &image.display().to_string(),
        sha256: None,
        options: Options {
            erase: false,
            test: true,
            speed: Some(8),
            copies: 1,
            verify: true,
        },
    };
    burn(&request, &optical);
    std::fs::remove_file(&image)?;

    let mut model = plugged;
    model.lang = Lang::En;
    model.notify = true;
    let _ = model.update(Message::StartWrite);
    for event in lock(&EVENTS).drain(..) {
        let _ = model.update(Message::Write(event));
    }
    assert_eq!(
        state(&model)["panel"]["report"]["title"],
        "TEST BURN FINISHED: the drive ran the burn of 5.0 KB with the laser off. Nothing was written to the disc."
    );
    assert_eq!(model.notice(), None);
    assert!(!sim.is_open());
    Ok(())
}

fn writing(model: &mut Model) {
    model.write = WriteState::Running {
        disk_id: "usb-S1".to_owned(),
        pid: Some(0),
        phase: Phase::Write,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    };
}

fn busy(model: &mut Model, action: VaultAction) {
    model.vault = VaultState::Busy {
        disk_id: "usb-S1".to_owned(),
        action,
        pid: Some(0),
        phase: None,
        done: 0,
        total: None,
        rate: 0.0,
    };
}

#[test]
fn a_stop_button_is_used_once() {
    let mut model = loaded();
    model.lang = Lang::En;
    writing(&mut model);
    assert_eq!(state(&model)["panel"]["cancel_enabled"], true);
    assert!(!model.update(Message::CancelWrite).is_empty());
    let panel = state(&model)["panel"].clone();
    assert_eq!(panel["cancel_enabled"], false);
    assert_eq!(panel["cancel"], "Stopping...");

    let mut model = loaded();
    model.lang = Lang::En;
    busy(&mut model, VaultAction::Add);
    let button = |model: &Model| state(model)["vault"]["buttons"][0].clone();
    assert_eq!(button(&model)["enabled"], true);
    assert!(
        !model
            .update(Message::Vault(VaultMessage::Cancel))
            .is_empty()
    );
    assert_eq!(button(&model)["enabled"], false);
    assert_eq!(button(&model)["label"], "Stopping...");
}

#[test]
fn a_disc_being_burned_holds_its_button_and_says_why() {
    let mut model = super::burn::chosen();
    model.lang = Lang::En;
    let _ = model.update(Message::StartWrite);
    let _ = model.update(Message::Write(Event::Started(0)));
    let _ = model.update(Message::Write(Event::Progress {
        phase: Phase::Write,
        done: 0,
        total: Some(2),
        rate: 0.0,
        copy: None,
    }));
    let panel = state(&model)["panel"].clone();
    assert_eq!(panel["kind"], "running");
    assert_eq!(panel["cancel_enabled"], false);
    assert_eq!(
        panel["note"],
        "This disc is being burned: it is not interrupted. Bonk stops when it ends."
    );
}

#[test]
fn a_vault_announces_its_own_end() {
    let mut model = loaded();
    model.notify = true;
    busy(&mut model, VaultAction::Add);
    let added = Event::Finished(Outcome::Vault(bonk_ui::event::VaultDone::Added {
        name: "arch.iso".to_owned(),
        bytes: 1,
    }));
    let _ = model.update(drive_event(&model, added));
    let notice = crate::settings::notice_in(&model, "vault");
    assert!(notice.contains("arch.iso"), "{notice}");
    assert_eq!(crate::settings::notice_in(&model, "write"), "null");
    assert_eq!(crate::settings::notice_in(&model, "download"), "null");
}
