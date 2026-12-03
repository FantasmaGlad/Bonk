use super::*;

pub(super) fn en_cours_d_ecriture() -> App {
    let mut app = app_avec_panneau();
    app.write = WriteState::Running {
        disk_id: "usb-cle".into(),
        pid: Some(7),
        phase: Phase::Write,
        done: 1,
        total: Some(2),
        rate: 0.0,
    };
    app
}

#[test]
fn write_stays_visible_if_the_disk_leaves_the_list() {
    let mut app = en_cours_d_ecriture();
    let _ = app.update(Message::Loaded(Ok(Vec::new())));
    assert!(contient(&app, "Annuler"));
    assert!(app.focus_order().contains(&Focus::Action));
    let mut app = en_cours_d_ecriture();
    let _ = app.update(Message::Loaded(Err("service absent".into())));
    assert!(contient(&app, "Annuler"));
}

#[test]
fn result_stays_until_closed() {
    let mut app = en_cours_d_ecriture();
    let _ = app.update(Message::Write(transfer::Event::Finished(Outcome::Failed {
        code: Some("E4001".into()),
        message: "clé débranchée".into(),
    })));
    let _ = app.update(Message::Loaded(Ok(Vec::new())));
    assert!(contient(
        &app,
        "ÉCHEC : Échec de l'écriture [E4001]. Clé débranchée. Voir « bonk explain E4001 »."
    ));
    assert!(matches!(app.write, WriteState::Finished { .. }));
    let _ = app.update(Message::Select("sata-libre".to_owned()));
    assert!(matches!(app.write, WriteState::Finished { .. }));
}

#[test]
fn closing_the_result_does_not_reopen_the_panel() {
    let mut app = en_cours_d_ecriture();
    let _ = app.update(Message::Write(transfer::Event::Finished(Outcome::Done {
        bytes: 2,
        verified: true,
        gpt_repaired: false,
        secure_boot: None,
        bios_boot: false,
    })));
    let _ = app.update(Message::DismissWrite);
    assert!(matches!(app.write, WriteState::Idle), "{:?}", app.write);
    assert!(app.selected.is_none());
}

#[test]
fn log_does_not_carry_the_image_path() {
    let mut app = app_avec_panneau();
    let _ = app.update(Message::ImageInput("/home/alice/secret.iso".into()));
    assert!(app.equivalents().iter().any(|c| c.contains("secret.iso")));
    assert!(!app.logged_equivalents().contains("secret.iso"));
}

#[test]
fn hash_and_raw_mode_reach_the_command() {
    let mut app = app_avec_panneau();
    let _ = app.update(Message::ImageInput("https://a.org/x.iso".into()));
    let _ = app.update(Message::HashInput("https://a.org/SHA256SUMS".into()));
    let _ = app.update(Message::ToggleRaw(true));
    let commandes = app.equivalents().join("\n");
    assert!(
        commandes.contains("--sha256-file https://a.org/SHA256SUMS --mode raw"),
        "{commandes}"
    );
}
