// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

pub(super) fn writing_in_progress() -> App {
    let mut app = app_with_panel();
    app.write = WriteState::Running {
        disk_id: "usb-key".into(),
        pid: Some(7),
        phase: Phase::Write,
        done: 1,
        total: Some(2),
        rate: 0.0,
        copy: None,
    };
    app
}

#[test]
fn write_stays_visible_if_the_disk_leaves_the_list() {
    let mut app = writing_in_progress();
    let _ = app.update(Message::Loaded(Ok(Vec::new())));
    assert!(shows(&app, "Annuler"));
    assert!(app.focus_order().contains(&Focus::Action));
    let mut app = writing_in_progress();
    let _ = app.update(Message::Loaded(Err("service absent".into())));
    assert!(shows(&app, "Annuler"));
}

#[test]
fn result_stays_until_closed() {
    let mut app = writing_in_progress();
    let _ = app.update(Message::Write(transfer::Event::Finished(Outcome::Failed {
        code: Some("E4001".into()),
        message: "drive unplugged".into(),
    })));
    let _ = app.update(Message::Loaded(Ok(Vec::new())));
    for line in [
        "ÉCHEC : Échec de l'écriture.",
        "Le disque est incomplet et ne démarrera pas. Réécrivez-le en entier avant de l'utiliser.",
        "Drive unplugged [E4001]",
        "Voir « bonk explain E4001 ».",
    ] {
        assert!(shows(&app, line), "{line}");
    }
    assert!(matches!(app.write, WriteState::Finished { .. }));
    let _ = app.update(Message::Select("sata-free".to_owned()));
    assert!(matches!(app.write, WriteState::Finished { .. }));
}

#[test]
fn a_read_back_that_may_have_read_memory_is_shown() {
    let mut app = writing_in_progress();
    let line = r#"{"event":"result","write":{"bytes":4000000},"verify":{"bytes":4000000,"cache_dropped":false},"gpt_repair":null}"#;
    let Some(event) = transfer::parse_line(line) else {
        panic!("{line}");
    };
    let _ = app.update(Message::Write(event));
    assert!(shows(
        &app,
        "ÉCRITURE TERMINÉE : 4,0 Mo écrits, relus et vérifiés (avertissement : cache du système non vidé, la relecture a pu lire la mémoire et non le disque)."
    ));
}

#[test]
fn closing_the_result_does_not_reopen_the_panel() {
    let mut app = writing_in_progress();
    let _ = app.update(Message::Write(transfer::Event::Finished(Outcome::Done {
        bytes: 2,
        verified: true,
        cache_kept: false,
        gpt_repaired: false,
        secure_boot: None,
        bios_boot: false,
        boots: false,
    })));
    let _ = app.update(Message::DismissWrite);
    assert!(matches!(app.write, WriteState::Idle), "{:?}", app.write);
    assert!(app.selected.is_none());
}

#[test]
fn log_does_not_carry_the_image_path() {
    let mut app = app_with_panel();
    let _ = app.update(Message::ImageInput("/home/alice/secret.iso".into()));
    assert!(app.equivalents().iter().any(|c| c.contains("secret.iso")));
    assert!(!app.logged_equivalents().contains("secret.iso"));
}

#[test]
fn hash_and_raw_mode_reach_the_command() {
    let mut app = app_with_panel();
    let _ = app.update(Message::ImageInput("https://a.org/x.iso".into()));
    let _ = app.update(Message::HashInput("https://a.org/SHA256SUMS".into()));
    let _ = app.update(Message::ToggleRaw(true));
    let commands = app.equivalents().join("\n");
    assert!(
        commands.contains("--sha256-file https://a.org/SHA256SUMS --mode raw"),
        "{commands}"
    );
}
