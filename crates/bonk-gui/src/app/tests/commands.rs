// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn equivalent_command_follows_the_view() {
    let mut app = loaded(sample());
    assert_eq!(app.equivalents(), ["bonk list"]);
    let _ = app.update(Message::ToggleAll(true));
    let _ = app.update(Message::ToggleInternal(true));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert_eq!(
        app.equivalents(),
        [
            "bonk list --show-internal --all",
            "bonk info usb-key --show-internal"
        ]
    );
    assert!(shows(
        &app,
        "bonk list --show-internal --all\nbonk info usb-key --show-internal"
    ));
    assert!(shows(&app, "Commande équivalente"));
}

#[test]
fn copy_button_takes_focus_and_keeps_the_view() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Copy);
    assert_eq!(app.focus, Some(Focus::Copy));
    assert_eq!(app.equivalents(), ["bonk list"]);
}

#[test]
fn interface_events_logged() {
    assert_eq!(
        ui_event(&Message::Settings(bonk_ui::settings::SettingsMessage::Open)),
        Some(("click_settings", String::new()))
    );
    assert_eq!(
        ui_event(&Message::ToggleInternal(true)),
        Some(("toggle_internal", "true".to_owned()))
    );
    assert_eq!(
        ui_event(&Message::Select("usb-key".to_owned())),
        Some(("select_disk", "usb-key".to_owned()))
    );
    assert_eq!(
        ui_event(&Message::Nav(Nav::Next)),
        Some(("key", "Next".to_owned()))
    );
    assert_eq!(
        ui_event(&Message::Copy),
        Some(("click_copy", String::new()))
    );
    assert_eq!(ui_event(&Message::Tick), None);
    assert_eq!(ui_event(&Message::Loaded(Ok(vec![]))), None);
}
