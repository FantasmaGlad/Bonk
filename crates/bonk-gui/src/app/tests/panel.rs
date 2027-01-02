// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::vault::VaultButton;

use super::*;

pub(super) fn age_the_choice(app: &mut App) {
    if let WriteState::Draft { chosen, .. } = &mut app.write {
        *chosen = Instant::now() - Duration::from_secs(5);
    }
}

pub(super) fn age_the_question(app: &mut App) {
    if let VaultState::Confirming { asked, .. } = &mut app.vault {
        *asked = Instant::now() - Duration::from_secs(5);
    }
}

pub(super) fn freeze_the_countdown(app: &mut App) {
    if let WriteState::Draft { chosen, .. } = &mut app.write {
        *chosen = Instant::now() + Duration::from_secs(60);
    }
}

pub(super) fn app_with_panel() -> App {
    let mut app = loaded(sample());
    app.program = PathBuf::from("/does/not/exist");
    let _ = app.update(Message::Select("usb-key".to_owned()));
    app
}

#[test]
fn write_panel_opens_only_on_an_offered_disk() {
    let mut app = loaded(sample());
    let _ = app.update(Message::ToggleAll(true));
    let _ = app.update(Message::Select("nvme-system".to_owned()));
    assert!(
        matches!(app.write, WriteState::Idle),
        "a forbidden disk has no panel"
    );
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert!(matches!(&app.write, WriteState::Draft { disk_id, .. } if disk_id == "usb-key"));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert!(
        matches!(app.write, WriteState::Idle),
        "deselecting closes the panel"
    );
    let _ = app.update(Message::Select("sata-free".to_owned()));
    assert!(matches!(app.write, WriteState::Idle));
    let _ = app.update(Message::ToggleInternal(true));
    assert!(matches!(&app.write, WriteState::Draft { disk_id, .. } if disk_id == "sata-free"));
    let _ = app.update(Message::ToggleInternal(false));
    assert!(matches!(app.write, WriteState::Idle));
}

#[test]
fn write_requires_an_image_and_three_seconds() {
    let mut app = app_with_panel();
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    freeze_the_countdown(&mut app);
    let _ = app.update(Message::StartWrite);
    assert!(
        matches!(app.write, WriteState::Draft { .. }),
        "the cooling-off delay has not passed"
    );
    age_the_choice(&mut app);
    let _ = app.update(Message::ImageInput("   ".to_owned()));
    let _ = app.update(Message::StartWrite);
    assert!(matches!(app.write, WriteState::Draft { .. }));
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    let _ = app.update(Message::StartWrite);
    assert!(matches!(&app.write, WriteState::Running { disk_id, .. } if disk_id == "usb-key"));
}

#[test]
fn the_countdown_starts_when_the_image_is_chosen() {
    let mut app = app_with_panel();
    assert!(shows(
        &app,
        "Écrire et effacer ce disque (choisir une image)"
    ));
    age_the_choice(&mut app);
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    assert!(shows(&app, "Écrire et effacer ce disque (dans 3 s)"));
    let _ = app.update(Message::StartWrite);
    assert!(
        matches!(app.write, WriteState::Draft { .. }),
        "the panel was open long before the image"
    );
}

#[test]
fn another_image_starts_the_countdown_again() {
    let mut app = app_with_panel();
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    let _ = app.update(Message::ImageInput("/tmp/y.img".to_owned()));
    let _ = app.update(Message::StartWrite);
    assert!(matches!(app.write, WriteState::Draft { .. }));
}

#[test]
fn disk_that_became_forbidden_is_not_written() {
    let mut app = app_with_panel();
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    let _ = app.update(Message::Loaded(Ok(vec![])));
    let _ = app.update(Message::StartWrite);
    assert!(matches!(app.write, WriteState::Idle));
}

pub(super) fn app_on_internal_disk() -> App {
    let mut app = App {
        model: Model {
            show_internal: true,
            ..Model::default()
        },
        program: PathBuf::from("/bonk-missing-program"),
        notifications: None,
        session: Session::default(),
        erase: Place::default(),
        erase_vault: Place::default(),
    };
    let _ = app.update(Message::Loaded(Ok(vec![disk(
        "sata-x",
        "/dev/sda",
        "Interne",
        Bus::Sata,
        vec![],
    )])));
    let _ = app.update(Message::Select("sata-x".to_owned()));
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    app
}

#[test]
fn internal_disk_asks_for_confirmation_before_starting() {
    let mut app = app_on_internal_disk();
    let _ = app.update(Message::StartWrite);
    assert!(app.confirming_internal);
    assert!(matches!(app.write, WriteState::Draft { .. }));
    for key in [Nav::Activate, Nav::Escape] {
        age_the_choice(&mut app);
        let _ = app.update(Message::StartWrite);
        assert!(app.confirming_internal);
        let _ = app.update(Message::Nav(key));
        assert!(!app.confirming_internal, "{key:?} gives up");
        assert!(matches!(app.write, WriteState::Draft { .. }));
    }
    age_the_choice(&mut app);
    let _ = app.update(Message::StartWrite);
    let _ = app.update(Message::ConfirmInternal);
    assert!(app.confirming_internal, "the delay starts with the warning");
    age_the_choice(&mut app);
    let _ = app.update(Message::ConfirmInternal);
    assert!(!app.confirming_internal);
    assert!(matches!(app.write, WriteState::Running { .. }));
}

#[test]
fn confirmation_request_warns_and_offers_both_choices() {
    let mut app = app_on_internal_disk();
    assert!(
        Simulator::new(app.view())
            .find("ATTENTION : DISQUE INTERNE")
            .is_err()
    );
    let _ = app.update(Message::StartWrite);
    let mut simulator = Simulator::new(app.view());
    assert!(simulator.find("ATTENTION : DISQUE INTERNE").is_ok());
    assert!(simulator.find("Renoncer").is_ok());
    assert!(
        simulator
            .find("Effacer ce disque interne (dans 3 s)")
            .is_ok()
    );
}

#[test]
fn removable_disk_asks_for_no_extra_confirmation() {
    let mut app = app_with_panel();
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    let _ = app.update(Message::StartWrite);
    assert!(!app.confirming_internal);
    assert!(matches!(app.write, WriteState::Running { .. }));
}

#[test]
fn progress_then_result() {
    let mut app = app_with_panel();
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    let _ = app.update(Message::StartWrite);
    let _ = app.update(Message::Write(transfer::Event::Started(4242)));
    let _ = app.update(Message::Write(transfer::Event::Progress {
        phase: Phase::Write,
        done: 1_000_000,
        total: Some(4_000_000),
        rate: 2e6,
        copy: None,
    }));
    assert!(matches!(
        &app.write,
        WriteState::Running {
            pid: Some(4242),
            done: 1_000_000,
            ..
        }
    ));
    for line in [
        "Image : x.img",
        "Disque : Test key, 16,0 Go",
        "Ne le débranchez pas avant le résultat.",
        "Écriture : 1,0 Mo sur 4,0 Mo  (2,0 Mo/s)",
    ] {
        assert!(shows(&app, line), "{line}");
    }
    assert!(shows(&app, "Annuler"));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert!(app.selected.is_none());
    assert!(matches!(app.write, WriteState::Running { .. }));
    assert!(shows(&app, "Annuler"));
    let _ = app.update(Message::Write(transfer::Event::Finished(Outcome::Done {
        bytes: 4_000_000,
        verified: true,
        cache_kept: false,
        gpt_repaired: true,
        secure_boot: None,
        bios_boot: false,
        boots: false,
    })));
    assert!(matches!(&app.write, WriteState::Finished { .. }));
    assert!(shows(
        &app,
        "ÉCRITURE TERMINÉE : 4,0 Mo écrits, relus et vérifiés."
    ));
    assert!(shows(&app, "GPT de secours réparé."));
    let _ = app.update(Message::DismissWrite);
    assert!(matches!(app.write, WriteState::Idle));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert!(matches!(app.write, WriteState::Draft { .. }));
}

#[test]
fn failure_shows_with_its_code_and_its_help_command() {
    let mut app = app_with_panel();
    app.write = WriteState::Running {
        disk_id: "usb-key".into(),
        pid: None,
        phase: Phase::Write,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    };
    let _ = app.update(Message::Write(transfer::Event::Finished(Outcome::Failed {
        code: Some("E4004".into()),
        message: "open refused".into(),
    })));
    assert!(shows(&app, "ÉCHEC : Ouverture du disque refusée."));
    assert!(shows(&app, "Le disque n'a pas été modifié."));
    assert!(shows(&app, "Open refused [E4004]"));
    assert!(shows(&app, "Voir « bonk explain E4004 »."));
}

#[test]
fn panel_shows_the_summary_and_the_countdown() {
    let app = app_with_panel();
    assert!(shows(&app, "ÉCRIRE UNE IMAGE SUR CE DISQUE"));
    assert!(shows(
        &app,
        "Toutes les données de ce disque seront effacées. Cette action est irréversible."
    ));
    assert!(shows(&app, "Disque effacé : Test key, 16,0 Go"));
    assert!(shows(&app, "Image : aucune choisie pour l'instant"));
    assert!(!shows(&app, "1 partition(s)"));
    let mut frozen = app_with_panel();
    let _ = frozen.update(Message::ImageInput("/tmp/x.img".to_owned()));
    freeze_the_countdown(&mut frozen);
    assert!(shows(&frozen, "Écrire et effacer ce disque (dans 3 s)"));
    let mut aged = app_with_panel();
    age_the_choice(&mut aged);
    assert!(shows(
        &aged,
        "Écrire et effacer ce disque (choisir une image)"
    ));
    let _ = aged.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut aged);
    assert!(shows(&aged, "Écrire et effacer ce disque"));
}

#[test]
fn countdown_decreases_with_elapsed_time() {
    assert_eq!(seconds_left(Duration::ZERO), 3);
    assert_eq!(seconds_left(Duration::from_millis(1)), 3);
    assert_eq!(seconds_left(Duration::from_secs(1)), 2);
    assert_eq!(seconds_left(Duration::from_millis(1500)), 2);
    assert_eq!(seconds_left(Duration::from_millis(2999)), 1);
    assert_eq!(seconds_left(Duration::from_secs(10)), 0);
}

#[test]
fn equivalent_command_includes_the_typed_write() {
    let mut app = app_with_panel();
    assert_eq!(app.equivalents().len(), 2);
    let _ = app.update(Message::ImageInput("/home/u/My images/a.iso".to_owned()));
    assert_eq!(
        app.equivalents().last().map(String::as_str),
        Some("bonk write usb-key '/home/u/My images/a.iso' --yes")
    );
}

#[test]
fn typed_path_is_never_logged() {
    let event = ui_event(&Message::ImageInput("/home/alice/secret.img".to_owned()));
    assert_eq!(event, Some(("type_image_path", "22 characters".to_owned())));
}

#[test]
fn chosen_image_fills_the_field() {
    let mut app = app_with_panel();
    let _ = app.update(Message::BrowseImage);
    assert_eq!(app.focus, Some(Focus::Browse));
    let _ = app.update(Message::ImagePicked(Some(PathBuf::from("/tmp/debian.iso"))));
    assert!(matches!(&app.write, WriteState::Draft { image, .. } if image == "/tmp/debian.iso"));
    assert!(
        app.equivalents()
            .iter()
            .any(|c| c.contains("/tmp/debian.iso"))
    );
    let _ = app.update(Message::ImagePicked(None));
    assert!(matches!(&app.write, WriteState::Draft { image, .. } if image == "/tmp/debian.iso"));
}

#[test]
fn chosen_path_is_never_logged() {
    let picked = Message::ImagePicked(Some(PathBuf::from("/home/alice/secret.iso")));
    assert_eq!(
        ui_event(&picked),
        Some(("image_picked", "chosen".to_owned()))
    );
    let none_picked = Message::ImagePicked(None);
    assert_eq!(
        ui_event(&none_picked),
        Some(("image_picked", "none".to_owned()))
    );
    assert_eq!(
        ui_event(&Message::BrowseImage),
        Some(("click_browse", String::new()))
    );
}

#[test]
fn keyboard_walks_the_panel_and_the_action_honors_the_delay() {
    let mut app = app_with_panel();
    app.focus = Some(Focus::Disk("usb-key".to_owned()));
    let _ = app.update(Message::ToggleAdvanced);
    app.focus = Some(Focus::Disk("usb-key".to_owned()));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Details));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Menu));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Advanced));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Image));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Browse));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Hash));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Raw));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Mbr));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Vault(VaultButton::Open)));
    nav(&mut app, Nav::Next);
    assert_eq!(app.focus, Some(Focus::Action));
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    app.focus = Some(Focus::Action);
    nav(&mut app, Nav::Activate);
    assert!(matches!(app.write, WriteState::Draft { .. }));
    age_the_choice(&mut app);
    nav(&mut app, Nav::Activate);
    assert!(matches!(app.write, WriteState::Running { .. }));
    let mut other = app_with_panel();
    let _ = other.update(Message::ToggleAll(true));
    other.focus = Some(Focus::Disk("usb-key".to_owned()));
    nav(&mut other, Nav::Down);
    assert_eq!(other.focus, Some(Focus::Disk("sata-free".to_owned())));
}

#[test]
fn keys_taken_by_the_field_are_not_commands() {
    assert!(matches!(
        map_key(
            &Key::Named(Named::Space),
            keyboard::Modifiers::empty(),
            false
        ),
        Some(Message::Nav(Nav::Activate))
    ));
}
