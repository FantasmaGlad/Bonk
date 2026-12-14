use bonk_ops::job::{UsbBurner, UsbDisc};

use super::super::burners::probed;
use super::*;

const BURNER: &str = "usb-001-004";

pub(super) fn probe() -> Value {
    json!({
        "device": "/dev/bus/usb/001/004",
        "serial": "",
        "model": "HL-DT-ST DVDRAM GP65NB60",
        "records": [0x09, 0x0A, 0x11],
        "disc": {"profile": 0x09, "state": "blank"},
    })
}

fn with_burner() -> Model {
    let mut model = android();
    let input = json!({"type": "burners", "burners": [probe()]});
    let message = message_of(&input, &model).unwrap_or(Message::Tick);
    let _ = model.update(message);
    model
}

pub(super) fn chosen() -> Model {
    let mut model = with_burner();
    let _ = model.update(Message::Select(BURNER.to_owned()));
    let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen = Instant::now()
            .checked_sub(Duration::from_secs(4))
            .unwrap_or(*chosen);
    }
    model
}

#[test]
fn a_probed_burner_is_listed_with_its_disc() {
    let model = with_burner();
    let drive = model.drive(BURNER);
    assert_eq!(
        drive.map(|drive| drive.records.clone()),
        Some(vec!["CD-R", "CD-RW", "DVD-R"])
    );
    let disc = drive.and_then(|drive| drive.disc.clone());
    assert_eq!(
        disc.map(|disc| (disc.kind, disc.state)),
        Some((Some("CD-R"), Some("blank")))
    );
    let card = &state(&model)["burners"]["cards"][0];
    assert_eq!(card["id"], BURNER);
    assert_eq!(card["model"], "HL-DT-ST DVDRAM GP65NB60");
    assert_eq!(card["selected"], false);
    assert_eq!(state(&android())["burners"], Value::Null);
}

#[test]
fn a_chosen_burner_shows_the_burn_panel_and_its_erase_option() {
    let mut model = chosen();
    let panel = &state(&model)["panel"];
    assert_eq!(panel["kind"], "burn_draft");
    assert_eq!(
        (&panel["erase"], &panel["enabled"]),
        (&json!(false), &json!(true))
    );
    let erase = message_of(&json!({"type": "erase", "on": true}), &model);
    let _ = model.update(erase.unwrap_or(Message::Tick));
    assert_eq!(state(&model)["panel"]["erase"], true);
    assert_eq!(state(&model)["burners"]["cards"][0]["selected"], true);
}

#[test]
fn start_asks_kotlin_to_burn_on_the_chosen_drive() {
    let mut model = chosen();
    let draft = draft_of(&model);
    let effects = model.update(Message::StartWrite);
    let out = effects_out(&mut model, effects, draft);
    assert_eq!(out[0]["do"], "burn");
    assert_eq!(out[0]["drive_id"], BURNER);
    assert_eq!(out[0]["device"], "/dev/bus/usb/001/004");
    assert_eq!(
        (&out[0]["image"], &out[0]["erase"]),
        (&json!("/x.iso"), &json!(false))
    );
    assert!(matches!(model.write, WriteState::Running { .. }));
}

#[test]
fn the_probe_answers_what_kotlin_sends_back() {
    let burner = UsbBurner {
        model: "HL-DT-ST DVDRAM GP65NB60".to_owned(),
        records: vec![0x09, 0x0A, 0x11],
        disc: Some(UsbDisc {
            profile: Some(0x09),
            state: Some("blank".to_owned()),
            size_bytes: None,
        }),
    };
    assert_eq!(
        probed(&burner),
        json!({
            "optical": true,
            "model": "HL-DT-ST DVDRAM GP65NB60",
            "records": [0x09, 0x0A, 0x11],
            "disc": {"profile": 0x09, "state": "blank", "size_bytes": null},
        })
    );
}
