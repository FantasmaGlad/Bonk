// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::CopyNumber;
use bonk_ops::job::{UsbBurner, UsbDisc};
use bonk_ui::burn::text as words;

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

fn age(model: &mut Model) {
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen = Instant::now()
            .checked_sub(Duration::from_secs(4))
            .unwrap_or(*chosen);
    }
}

pub(super) fn chosen() -> Model {
    let mut model = with_burner();
    let _ = model.update(Message::Select(BURNER.to_owned()));
    let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
    age(&mut model);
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
    assert_eq!(out[0]["image"], "/x.iso");
    assert_eq!(
        out[0]["options"],
        json!({"erase": false, "test": false, "speed": null, "copies": 1, "verify": true})
    );
    assert!(matches!(model.write, WriteState::Running { .. }));
}

fn send(model: &mut Model, inputs: &[Value]) {
    for input in inputs {
        let message = message_of(input, model);
        assert!(message.is_some(), "refused by Rust: {input}");
        let _ = model.update(message.unwrap_or(Message::Tick));
    }
}

pub(super) fn with_options() -> Model {
    let mut model = chosen();
    send(
        &mut model,
        &[
            json!({"type": "advanced"}),
            json!({"type": "erase", "on": true}),
            json!({"type": "speed", "value": "8"}),
            json!({"type": "copies", "value": "3"}),
            json!({"type": "verify", "on": false}),
        ],
    );
    model
}

#[test]
fn the_options_of_a_burn_are_in_the_advanced_section() {
    let mut model = chosen();
    assert_eq!(state(&model)["panel"]["options"], Value::Null);
    model.lang = Lang::En;
    send(&mut model, &[json!({"type": "advanced"})]);
    assert_eq!(
        state(&model)["panel"]["options"],
        json!({
            "test": false,
            "test_label": words::test_label(Lang::En),
            "speed": "",
            "speed_label": words::speed_label(Lang::En),
            "speed_hint": words::speed_hint(Lang::En),
            "copies": "",
            "copies_label": words::copies_label(Lang::En),
            "copies_hint": words::copies_hint(Lang::En),
            "verify": true,
            "verify_label": words::verify_label(Lang::En),
        })
    );
}

#[test]
fn each_option_reaches_the_banner_and_the_burn_asked_of_kotlin() {
    let mut model = with_options();
    let panel = &state(&model)["panel"];
    assert_eq!(
        panel["warnings"],
        json!(words::warnings(model.lang, &model.burn))
    );
    assert_eq!(panel["warnings"].as_array().map(Vec::len), Some(4));
    assert_eq!(panel["enabled"], true);
    let draft = draft_of(&model);
    let effects = model.update(Message::StartWrite);
    let out = effects_out(&mut model, effects, draft);
    assert_eq!(
        out[0]["options"],
        json!({"erase": true, "test": false, "speed": 8, "copies": 3, "verify": false})
    );
}

#[test]
fn a_forbidden_option_shows_the_refusal_of_the_rule_and_burns_nothing() {
    let test = json!({"type": "test", "on": true});
    let speed = |typed: &str| json!({"type": "speed", "value": typed});
    let copies = |typed: &str| json!({"type": "copies", "value": typed});
    for (inputs, refusal) in [
        (vec![copies("0")], "A burn makes one copy or more."),
        (
            vec![test.clone(), copies("2")],
            "A test burn writes nothing, so it makes no copies.",
        ),
        (
            vec![test.clone(), json!({"type": "erase", "on": true})],
            "A test burn writes nothing, so it erases nothing.",
        ),
        (
            vec![speed("0")],
            "A burn speed is a multiple of 1x, from 1.",
        ),
        (vec![speed("70000")], "The speed goes up to 65535."),
    ] {
        let mut model = chosen();
        model.lang = Lang::En;
        send(&mut model, &inputs);
        let panel = &state(&model)["panel"];
        assert_eq!(panel["refusal"], refusal);
        assert_eq!(panel["enabled"], false, "{refusal}");
        let draft = draft_of(&model);
        let effects = model.update(Message::StartWrite);
        assert!(effects_out(&mut model, effects, draft).is_empty());
    }
}

#[test]
fn a_test_burn_is_refused_until_the_disc_takes_one() {
    let mut model = chosen();
    let mut other = probe();
    other["disc"]["profile"] = json!(0x1A);
    let test = json!({"type": "test", "on": true});
    send(
        &mut model,
        &[test, json!({"type": "burners", "burners": [other]})],
    );
    let refusal = state(&model)["panel"]["refusal"].clone();
    assert!(
        refusal.as_str().is_some_and(|text| text.contains("DVD+RW")),
        "{refusal}"
    );
    assert_eq!(
        effects_out(&mut model, vec![Effect::Enumerate], None),
        [json!({"do": "enumerate", "burner": "/dev/bus/usb/001/004"})]
    );
    send(
        &mut model,
        &[json!({"type": "burners", "burners": [probe()]})],
    );
    assert_eq!(state(&model)["panel"]["refusal"], Value::Null);
    assert_eq!(state(&model)["panel"]["enabled"], false, "another disc");
    age(&mut model);
    assert_eq!(state(&model)["panel"]["enabled"], true);
}

#[test]
fn a_missing_flag_never_drops_the_read_back() {
    let model = chosen();
    assert!(message_of(&json!({"type": "verify"}), &model).is_none());
}

pub(super) fn awaiting_a_disc() -> Model {
    let mut model = with_options();
    let _ = model.update(Message::StartWrite);
    let _ = model.update(Message::Write(Event::Progress {
        phase: Phase::Insert,
        done: 0,
        total: None,
        rate: 0.0,
        copy: Some(CopyNumber { number: 2, of: 3 }),
    }));
    model
}

#[test]
fn the_screen_numbers_the_disc_and_asks_for_it() {
    let mut model = awaiting_a_disc();
    model.lang = Lang::En;
    let panel = &state(&model)["panel"];
    assert_eq!(panel["disc"], "Disc 2 of 3");
    assert_eq!(panel["line"], "Insert the next blank disc...");
    assert_eq!(panel["awaits_disc"], true);
    let _ = model.update(Message::Write(Event::Progress {
        phase: Phase::Write,
        done: 1 << 20,
        total: Some(4 << 20),
        rate: 1_048_576.0,
        copy: Some(CopyNumber { number: 2, of: 3 }),
    }));
    assert_eq!(state(&model)["panel"]["awaits_disc"], false);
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
