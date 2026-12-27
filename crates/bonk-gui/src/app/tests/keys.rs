// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;
use bonk_ui::settings::SettingsMessage;

pub(super) fn nav(app: &mut App, nav: Nav) {
    let _ = app.update(Message::Nav(nav));
}

pub(super) fn with_all_shown() -> App {
    let mut app = loaded(sample());
    let _ = app.update(Message::ToggleAll(true));
    let _ = app.update(Message::ToggleInternal(true));
    app.focus = None;
    app
}

#[test]
fn tab_walks_the_commands_then_the_disks_and_wraps() {
    let mut app = with_all_shown();
    let mut seen = Vec::new();
    for _ in 0..16 {
        nav(&mut app, Nav::Next);
        seen.push(app.focus.clone());
    }
    assert_eq!(
        seen,
        [
            Some(Focus::Tor),
            Some(Focus::Catalog),
            Some(Focus::Library),
            Some(Focus::Settings),
            Some(Focus::Disk("nvme-system".to_owned())),
            Some(Focus::Disk("usb-key".to_owned())),
            Some(Focus::Disk("sata-free".to_owned())),
            Some(Focus::Copy),
            Some(Focus::Tor),
            Some(Focus::Catalog),
            Some(Focus::Library),
            Some(Focus::Settings),
            Some(Focus::Disk("nvme-system".to_owned())),
            Some(Focus::Disk("usb-key".to_owned())),
            Some(Focus::Disk("sata-free".to_owned())),
            Some(Focus::Copy),
        ]
    );
}

#[test]
fn incognito_button_toggles_tor_by_keyboard_or_leads_to_the_project() {
    let mut app = with_all_shown();
    app.focus = Some(Focus::Tor);
    let effects = app.model.update(Message::Nav(Nav::Activate));
    assert_eq!(
        effects,
        vec![Effect::OpenLink(
            bonk_ui::incognito::TorSource::DESKTOP.link
        )]
    );
    let _ = app.update(Message::TorDetected(Some(
        "socks5h://127.0.0.1:9050".to_owned(),
    )));
    nav(&mut app, Nav::Activate);
    assert!(app.incognito());
    nav(&mut app, Nav::Activate);
    assert!(!app.incognito());
}

#[test]
fn offline_the_incognito_button_leaves_the_order() {
    let mut app = with_all_shown();
    let _ = app.update(Message::Settings(SettingsMessage::Offline(true)));
    assert!(!app.focus_order().contains(&Focus::Tor));
}

#[test]
fn shift_tab_goes_back_and_starts_with_the_last() {
    let mut app = with_all_shown();
    nav(&mut app, Nav::Previous);
    assert_eq!(app.focus, Some(Focus::Copy));
    nav(&mut app, Nav::Previous);
    assert_eq!(app.focus, Some(Focus::Disk("sata-free".to_owned())));
    nav(&mut app, Nav::Previous);
    assert_eq!(app.focus, Some(Focus::Disk("usb-key".to_owned())));
}

#[test]
fn space_acts_like_a_click() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    app.focus = Some(Focus::Internal);
    nav(&mut app, Nav::Activate);
    assert!(app.show_internal);
    nav(&mut app, Nav::Activate);
    assert!(!app.show_internal);

    app.focus = Some(Focus::All);
    nav(&mut app, Nav::Activate);
    assert!(app.show_all);

    let _ = app.update(Message::Settings(SettingsMessage::Close));
    app.focus = Some(Focus::Disk("usb-key".to_owned()));
    nav(&mut app, Nav::Activate);
    assert_eq!(app.selected.as_deref(), Some("usb-key"));
    nav(&mut app, Nav::Activate);
    assert_eq!(app.selected, None);

    app.focus = Some(Focus::Settings);
    nav(&mut app, Nav::Activate);
    assert_eq!(app.screen, bonk_ui::settings::Screen::Settings);
    nav(&mut app, Nav::Escape);
    assert_eq!(app.screen, bonk_ui::settings::Screen::Main);
    assert_eq!(app.focus, Some(Focus::Settings));
}

#[test]
fn the_privacy_policy_is_the_last_stop_of_the_settings() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    nav(&mut app, Nav::Previous);
    assert_eq!(app.focus, Some(Focus::Privacy));
    let effects = app.model.update(Message::Nav(Nav::Activate));
    assert_eq!(
        effects,
        vec![bonk_ui::model::Effect::OpenLink(
            "https://bonk-os.app/fr/privacy/"
        )]
    );
}

#[test]
fn a_click_on_the_privacy_policy_only_asks_for_it() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = loaded(sample());
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    let mut simulator = Simulator::with_size(
        iced::Settings::default(),
        Size::new(960.0, 1600.0),
        app.view(),
    );
    simulator.click("Politique de confidentialité")?;
    let messages: Vec<Message> = simulator.into_messages().collect();
    assert!(
        matches!(
            messages.as_slice(),
            [Message::Settings(SettingsMessage::Privacy)]
        ),
        "{messages:?}"
    );
    Ok(())
}

#[test]
fn nothing_is_activated_without_focus() {
    let mut app = loaded(sample());
    nav(&mut app, Nav::Activate);
    assert!(!app.show_all && !app.show_internal && app.selected.is_none() && !app.loading);
}

#[test]
fn arrows_move_between_disks() {
    let mut app = with_all_shown();
    app.focus = Some(Focus::Settings);
    nav(&mut app, Nav::Down);
    assert_eq!(app.focus, Some(Focus::Disk("nvme-system".to_owned())));
    nav(&mut app, Nav::Down);
    nav(&mut app, Nav::Down);
    assert_eq!(app.focus, Some(Focus::Disk("sata-free".to_owned())));
    nav(&mut app, Nav::Down);
    assert_eq!(app.focus, Some(Focus::Disk("sata-free".to_owned())));
    nav(&mut app, Nav::Up);
    nav(&mut app, Nav::Up);
    nav(&mut app, Nav::Up);
    assert_eq!(app.focus, Some(Focus::Disk("nvme-system".to_owned())));
}

#[test]
fn escape_closes_the_detail_then_drops_focus() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Select("usb-key".to_owned()));
    nav(&mut app, Nav::Escape);
    assert_eq!(app.selected, None);
    assert_eq!(app.focus, Some(Focus::Disk("usb-key".to_owned())));
    nav(&mut app, Nav::Escape);
    assert_eq!(app.focus, None);
}

#[test]
fn focus_leaves_a_disappearing_disk() {
    let mut app = with_all_shown();
    app.focus = Some(Focus::Disk("sata-free".to_owned()));
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    let _ = app.update(Message::ToggleInternal(false));
    assert_eq!(app.focus, Some(Focus::Internal));
    let _ = app.update(Message::Settings(SettingsMessage::Close));
    app.focus = Some(Focus::Disk("sata-free".to_owned()));
    let _ = app.update(Message::Loaded(Ok(vec![])));
    assert_eq!(app.focus, None);
    let mut app = with_all_shown();
    app.focus = Some(Focus::Disk("usb-key".to_owned()));
    let _ = app.update(Message::Loaded(Err("failure".to_owned())));
    assert_eq!(app.focus, None);
    nav(&mut app, Nav::Next);
    nav(&mut app, Nav::Previous);
    assert_eq!(app.focus, Some(Focus::Copy));
}

#[test]
fn click_gives_focus_to_the_widget() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert_eq!(app.focus, Some(Focus::Disk("usb-key".to_owned())));
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    let _ = app.update(Message::ToggleAll(true));
    assert_eq!(app.focus, Some(Focus::All));
    let _ = app.update(Message::Tick);
    assert_eq!(app.focus, Some(Focus::All));
}

#[test]
fn keys_to_actions() {
    use keyboard::Modifiers as M;
    let tab = Key::Named(Named::Tab);
    let nav_de = |key: &Key, mods: M, repeat: bool| match map_key(key, mods, repeat) {
        Some(Message::Nav(n)) => Some(n),
        _ => None,
    };
    assert_eq!(nav_de(&tab, M::empty(), false), Some(Nav::Next));
    assert_eq!(nav_de(&tab, M::SHIFT, false), Some(Nav::Previous));
    assert_eq!(
        nav_de(&Key::Named(Named::Space), M::empty(), false),
        Some(Nav::Activate)
    );
    assert_eq!(
        nav_de(&Key::Named(Named::Enter), M::empty(), false),
        Some(Nav::Activate)
    );
    assert_eq!(
        nav_de(&Key::Named(Named::ArrowDown), M::empty(), false),
        Some(Nav::Down)
    );
    assert_eq!(
        nav_de(&Key::Named(Named::ArrowUp), M::empty(), false),
        Some(Nav::Up)
    );
    assert_eq!(
        nav_de(&Key::Named(Named::Escape), M::empty(), false),
        Some(Nav::Escape)
    );
    assert_eq!(nav_de(&tab, M::CTRL, false), None);
    assert_eq!(nav_de(&tab, M::ALT, false), None);
    assert_eq!(nav_de(&Key::Named(Named::Space), M::empty(), true), None);
    assert_eq!(nav_de(&tab, M::empty(), true), Some(Nav::Next));
    assert_eq!(nav_de(&Key::Character("a".into()), M::empty(), false), None);
}

#[test]
fn up_from_the_copy_button_returns_to_the_last_disk() {
    let mut app = with_all_shown();
    app.focus = Some(Focus::Copy);
    nav(&mut app, Nav::Up);
    assert_eq!(app.focus, Some(Focus::Disk("sata-free".to_owned())));
    nav(&mut app, Nav::Down);
    assert_eq!(app.focus, Some(Focus::Disk("sata-free".to_owned())));
    let mut empty = loaded(vec![]);
    empty.focus = Some(Focus::Copy);
    nav(&mut empty, Nav::Up);
    assert_eq!(empty.focus, Some(Focus::Copy));
}
