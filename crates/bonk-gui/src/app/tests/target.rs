// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

const OTHER: &str = "usb-other";

fn two_keys() -> App {
    let mut app = loaded(vec![
        disk("usb-key", "/dev/sdb", "Test key", Bus::Usb, vec![]),
        disk(OTHER, "/dev/sdc", "Other key", Bus::Usb, vec![]),
    ]);
    app.program = PathBuf::from("/does/not/exist");
    let _ = app.update(Message::Select("usb-key".to_owned()));
    app
}

fn ready_to_write() -> App {
    let mut app = two_keys();
    let _ = app.update(Message::ToggleAdvanced);
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    app
}

fn press(app: &mut App, key: Named) {
    if let Some(message) = map_key(&Key::Named(key), keyboard::Modifiers::empty(), false) {
        let _ = app.update(message);
    }
}

fn nothing_written(app: &App) -> bool {
    !matches!(app.write, WriteState::Running { .. })
}

#[test]
fn escape_then_enter_writes_nothing() {
    let mut app = ready_to_write();
    app.focus = Some(Focus::Action);
    press(&mut app, Named::Escape);
    assert!(!shows(&app, "Écrire et effacer ce disque"));
    press(&mut app, Named::Enter);
    assert!(nothing_written(&app), "{:?}", app.write);
}

fn in_the_image_field(app: &mut App, keys: &[Named]) -> Result<(), Box<dyn std::error::Error>> {
    let mut simulator = Simulator::with_size(
        iced::Settings::default(),
        Size::new(1200.0, 1200.0),
        app.view(),
    );
    simulator.click("/tmp/x.img")?;
    let mut messages = Vec::new();
    for key in keys {
        if simulator.tap_key(*key) == iced::event::Status::Ignored {
            messages.extend(map_key(
                &Key::Named(*key),
                keyboard::Modifiers::empty(),
                false,
            ));
        }
    }
    messages.extend(simulator.into_messages());
    assert!(!messages.is_empty(), "the field took no key");
    for message in messages {
        let _ = app.update(message);
    }
    Ok(())
}

#[test]
fn enter_in_the_image_field_writes_nothing() -> Result<(), Box<dyn std::error::Error>> {
    for keys in [&[Named::Enter][..], &[Named::Tab, Named::Enter]] {
        let mut app = ready_to_write();
        in_the_image_field(&mut app, keys)?;
        assert!(nothing_written(&app), "{keys:?}: {:?}", app.write);
        assert_eq!(app.focus, Some(Focus::Action), "{keys:?}");
    }
    Ok(())
}

#[test]
fn enter_in_the_image_field_of_a_burn_burns_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = burn::burner_chosen();
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    app.advanced = true;
    app.burn.erase = true;
    in_the_image_field(&mut app, &[Named::Enter])?;
    assert!(nothing_written(&app), "{:?}", app.write);
    Ok(())
}

fn confirming_the_first() -> App {
    let mut app = two_keys();
    app.vault = VaultState::NotVault {
        disk_id: "usb-key".to_owned(),
    };
    let _ = app.update(Message::Vault(VaultMessage::Prepare));
    age_the_question(&mut app);
    app
}

#[test]
fn another_disk_closes_the_vault_of_the_first() {
    for waiting in [false, true] {
        let mut app = confirming_the_first();
        if waiting {
            app.vault = VaultState::NotVault {
                disk_id: "usb-key".to_owned(),
            };
        }
        let _ = app.update(Message::Select(OTHER.to_owned()));
        let _ = app.update(Message::Vault(VaultMessage::Prepare));
        age_the_question(&mut app);
        let _ = app.update(Message::Vault(VaultMessage::Confirm));
        assert!(!app.vault.is_busy(), "{:?}", app.vault);
        assert!(app.vault_confirmation().is_none());
    }
}

#[test]
fn enter_never_reaches_a_draft_hidden_by_the_vault() {
    let mut app = ready_to_write();
    app.focus = Some(Focus::Action);
    let _ = app.update(Message::Vault(VaultMessage::Open));
    let _ = app.update(Message::Vault(VaultMessage::Event(
        transfer::Event::Finished(Outcome::Failed {
            code: Some("E7003".to_owned()),
            message: "no vault".to_owned(),
        }),
    )));
    assert!(!shows(&app, "Écrire et effacer ce disque"));
    assert_eq!(app.focus, None);
    age_the_choice(&mut app);
    app.focus = Some(Focus::Action);
    press(&mut app, Named::Enter);
    assert!(nothing_written(&app), "{:?}", app.write);
    let _ = app.update(Message::StartWrite);
    assert!(nothing_written(&app), "{:?}", app.write);
}

fn busy(app: &mut App) {
    app.vault = VaultState::NotVault {
        disk_id: "usb-key".to_owned(),
    };
    let _ = app.update(Message::Vault(VaultMessage::Prepare));
    age_the_question(app);
    let _ = app.update(Message::Vault(VaultMessage::Confirm));
    let _ = app.update(Message::Vault(VaultMessage::Event(
        transfer::Event::Started(7),
    )));
}

fn shown_in_both_widths(app: &App, text: &str) -> bool {
    [700.0, 1200.0].into_iter().all(|width| {
        let size = Size::new(width, 1400.0);
        let mut simulator = Simulator::with_size(iced::Settings::default(), size, app.view());
        simulator.find(text).is_ok()
    })
}

#[test]
fn a_vault_at_work_and_its_result_outlive_the_disk() {
    let mut app = two_keys();
    busy(&mut app);
    let _ = app.update(Message::Loaded(Ok(Vec::new())));
    assert!(shown_in_both_widths(&app, "Préparation du coffre..."));
    assert!(shown_in_both_widths(&app, "Annuler"));
    let _ = app.update(Message::Vault(VaultMessage::Event(
        transfer::Event::Finished(Outcome::Failed {
            code: Some("E4001".to_owned()),
            message: "drive unplugged".to_owned(),
        }),
    )));
    assert!(shown_in_both_widths(&app, "OK"));
    assert!(shown_in_both_widths(&app, "Disque : Test key, 16,0 Go"));
    let _ = app.update(Message::Vault(VaultMessage::Back));
    assert!(matches!(app.vault, VaultState::Closed), "{:?}", app.vault);
}

#[test]
fn the_other_disk_says_why_its_buttons_wait_for_the_vault() -> Result<(), Box<dyn std::error::Error>>
{
    let mut app = two_keys();
    busy(&mut app);
    let _ = app.update(Message::Select(OTHER.to_owned()));
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    for shown in [
        "Préparation du coffre...",
        "Disque : Test key, 16,0 Go",
        "Disque effacé : Other key, 16,0 Go",
        "Une action sur le coffre est en cours : l'écriture attend sa fin.",
    ] {
        assert!(shown_in_both_widths(&app, shown), "{shown}");
    }
    let size = Size::new(1200.0, 1400.0);
    let mut simulator = Simulator::with_size(iced::Settings::default(), size, app.view());
    simulator.click("Écrire et effacer ce disque")?;
    simulator.click("Utiliser comme coffre (plusieurs images ISO)...")?;
    assert_eq!(simulator.into_messages().count(), 0);
    Ok(())
}

#[test]
fn the_field_is_released_only_when_the_focus_goes_elsewhere() {
    let (image, action) = (Some(&Focus::Image), Some(&Focus::Action));
    assert!(leaves_the_field(image, action));
    for (before, after) in [(action, image), (action, action), (image, None)] {
        assert!(!leaves_the_field(before, after), "{before:?} {after:?}");
    }
}
