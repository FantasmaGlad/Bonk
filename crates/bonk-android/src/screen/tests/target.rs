// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

const FIRST: &str = "usb-S1-001-002";
const SECOND: &str = "usb-S2-001-003";

fn two_keys() -> Model {
    let mut second = usb();
    second["device"] = json!("/dev/bus/usb/001/003");
    second["serial"] = json!("S2");
    let mut model = android();
    model.lang = Lang::En;
    let _ = tell(
        &mut model,
        &json!({"type": "disks", "disks": [usb(), second]}),
    );
    let _ = tell(&mut model, &json!({"type": "select", "id": FIRST}));
    model
}

fn tell(model: &mut Model, input: &Value) -> Vec<Value> {
    let draft = draft_of(model);
    let effects = message_of(input, model).map_or_else(Vec::new, |message| model.update(message));
    effects_out(model, effects, draft)
}

fn press(model: &mut Model, action: &str) -> Vec<Value> {
    tell(model, &json!({"type": "vault", "action": action}))
}

fn age_the_question(model: &mut Model) {
    if let VaultState::Confirming { asked, .. } = &mut model.vault {
        *asked -= Duration::from_secs(4);
    }
}

fn refuse(model: &mut Model, code: &str) {
    let _ = tell(
        model,
        &json!({"type": "failed", "message": "refused", "code": code}),
    );
}

#[test]
fn the_vault_of_a_key_never_shows_nor_acts_under_another() {
    let mut model = two_keys();
    let _ = press(&mut model, "open");
    refuse(&mut model, "E7003");
    let _ = press(&mut model, "prepare");
    age_the_question(&mut model);
    let _ = tell(&mut model, &json!({"type": "select", "id": SECOND}));
    assert_eq!(state(&model)["vault"], Value::Null);
    assert_eq!(press(&mut model, "confirm"), [] as [Value; 0]);
}

#[test]
fn a_vault_read_for_the_first_key_does_not_open_under_the_second() {
    let mut model = two_keys();
    let _ = press(&mut model, "open");
    let _ = tell(&mut model, &json!({"type": "select", "id": SECOND}));
    refuse(&mut model, "E7003");
    assert_eq!(state(&model)["vault"], Value::Null);
}

#[test]
fn a_vault_at_work_stays_on_screen_without_its_key() {
    let mut model = two_keys();
    let _ = press(&mut model, "open");
    refuse(&mut model, "E7003");
    let _ = press(&mut model, "prepare");
    assert!(press(&mut model, "confirm").is_empty(), "too early");
    age_the_question(&mut model);
    assert_eq!(press(&mut model, "confirm")[0]["action"], "init");
    let _ = tell(&mut model, &json!({"type": "disks", "disks": []}));
    for stage in ["at work", "ended"] {
        let vault = state(&model)["vault"].clone();
        assert_eq!(vault["disk_id"], FIRST, "{stage}");
        assert_eq!(vault["stands"], true, "{stage}");
        assert_eq!(vault["lines"][0], "Disk: UDisk, 32.0 GB", "{stage}");
        refuse(&mut model, "E4001");
    }
    assert_eq!(press(&mut model, "back"), [] as [Value; 0]);
    assert_eq!(state(&model)["vault"], Value::Null);
}

#[test]
fn a_file_of_the_device_shows_its_name_and_never_its_number() {
    let mut model = two_keys();
    for (name, line) in [
        (json!("debian.iso"), "Image: debian.iso"),
        (Value::Null, "Image: file chosen on this device"),
    ] {
        let picked = json!({"type": "picked", "value": "/proc/self/fd/87", "name": name});
        let _ = tell(&mut model, &picked);
        let panel = state(&model)["panel"].clone();
        assert_eq!(panel["image_line"], line);
        assert_eq!(panel["image"], "");
        let draft = draft_of(&model).unwrap_or_default();
        assert_eq!(draft["image"], "/proc/self/fd/87");
    }
}

fn downloading(model: &mut Model) {
    model.browse.download = Some(bonk_ui::browse::DownloadState::Running {
        id: "debian-live".to_owned(),
        pid: Some(0),
        step: None,
    });
}

#[test]
fn during_a_download_nothing_starts_on_a_key_and_the_screen_says_why() {
    const REASON: &str = "An image is downloading: writing waits for it to end.";
    let mut model = two_keys();
    let _ = tell(&mut model, &json!({"type": "image", "value": "/x.iso"}));
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen -= Duration::from_secs(4);
    }
    downloading(&mut model);
    let panel = state(&model)["panel"].clone();
    assert_eq!(
        (&panel["enabled"], &panel["vault_enabled"]),
        (&json!(false), &json!(false))
    );
    assert_eq!(panel["refusal"], REASON);
    assert!(tell(&mut model, &json!({"type": "start"})).is_empty());
    assert!(press(&mut model, "open").is_empty() && !model.vault.is_busy());

    model.browse.download = None;
    let _ = press(&mut model, "open");
    refuse(&mut model, "E7003");
    let _ = press(&mut model, "prepare");
    age_the_question(&mut model);
    downloading(&mut model);
    let vault = state(&model)["vault"].clone();
    assert_eq!(vault["buttons"][0]["enabled"], false);
    assert_eq!(vault["note"], REASON);
    assert!(press(&mut model, "confirm").is_empty());
}

#[test]
fn a_vault_action_asked_to_stop_says_it_and_asks_once() {
    let mut model = two_keys();
    let _ = press(&mut model, "open");
    refuse(&mut model, "E7003");
    let _ = press(&mut model, "prepare");
    age_the_question(&mut model);
    let _ = press(&mut model, "confirm");
    let cancel = Message::Vault(VaultMessage::Cancel);
    assert_eq!(model.update(cancel.clone()), [Effect::CancelWrite(0)]);
    assert_eq!(model.update(cancel), []);
    let vault = state(&model)["vault"].clone();
    assert_eq!(vault["buttons"][0]["label"], "Stopping...");
    assert_eq!(vault["buttons"][0]["enabled"], false);
    assert!(
        vault["lines"]
            .to_string()
            .contains("Keep the drive plugged in until the result.")
    );
}
