// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::{Event, mouse};
use iced_test::Selector;
use iced_test::core::clipboard;
use iced_test::core::widget::{Operation, operation};
use iced_test::runtime::user_interface::Cache;
use iced_test::selector::Candidate;

use super::fields::{Window, carry_out, headless};
use super::languages::SMALLEST;
use super::narrow::{draft, failed, running, vault_busy, vault_confirming};
use super::*;

fn offset(ui: &mut Window<'_>, renderer: &iced::Renderer) -> f32 {
    let mut find = (|candidate: Candidate<'_>| match candidate {
        Candidate::Scrollable { translation, .. } => Some(translation.y),
        _ => None,
    })
    .find();
    ui.operate(renderer, &mut operation::black_box(&mut find));
    match find.finish() {
        operation::Outcome::Some(found) => found.unwrap_or(f32::NAN),
        _ => f32::NAN,
    }
}

fn scrolled_then(mut app: App, size: Size, message: Message) -> (f32, f32) {
    let mut renderer = headless();
    let mut ui = Window::build(app.view(), size, Cache::default(), &mut renderer);
    let down = Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -60.0 },
    });
    let _ = ui.update(
        &[down],
        mouse::Cursor::Available(iced::Point::new(100.0, size.height * 0.6)),
        &mut renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    let before = offset(&mut ui, &renderer);
    let cache = ui.into_cache();
    let task = app.update(message);
    let mut ui = Window::build(app.view(), size, cache, &mut renderer);
    carry_out(task, &mut ui, &renderer);
    (before, offset(&mut ui, &renderer))
}

#[test]
fn narrow_a_panel_that_arrives_is_brought_into_view() {
    let listed = |event| Message::Vault(VaultMessage::Event(event));
    for (app, message) in [
        (draft(Lang::Fr), Message::StartWrite),
        (running(Lang::Fr), Message::Write(failed())),
        (
            vault_confirming(Lang::Fr),
            Message::Vault(VaultMessage::Confirm),
        ),
        (vault_busy(Lang::Fr), listed(failed())),
    ] {
        let name = format!("{message:?}");
        let (before, after) = scrolled_then(app, SMALLEST, message);
        assert!(before > 0.0, "{name}: {before}");
        assert_eq!(after, 0.0, "{name}");
    }
}

pub(super) fn among_many_drives() -> App {
    let many = (0..12).map(|i| disk(&format!("usb-{i}"), "/dev/sdb", "Key", Bus::Usb, vec![]));
    let mut app = loaded(many.collect());
    app.program = PathBuf::from("/does/not/exist");
    let _ = app.update(Message::Select("usb-3".to_owned()));
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    app
}

#[test]
fn below_900_a_panel_that_arrives_is_brought_into_view() {
    let size = Size::new(700.0, 640.0);
    let (before, after) = scrolled_then(among_many_drives(), size, Message::StartWrite);
    assert!(before > 0.0 && after == 0.0, "{before} {after}");
}

#[test]
fn nothing_else_moves_what_the_person_scrolled() {
    let wide = Size::new(960.0, 640.0);
    let started = Message::Write(transfer::Event::Started(7));
    for (app, size, message) in [
        (running(Lang::Fr), SMALLEST, started),
        (
            among_many_drives(),
            SMALLEST,
            Message::Vault(VaultMessage::Open),
        ),
        (among_many_drives(), wide, Message::StartWrite),
    ] {
        let name = format!("{message:?}");
        let (before, after) = scrolled_then(app, size, message);
        assert!(before > 0.0 && after == before, "{name}: {before} {after}");
    }
}

#[test]
fn the_keyboard_brings_the_active_panel_into_view() {
    for (width, height) in [(480.0, 480.0), (700.0, 480.0), (880.0, 640.0)] {
        let mut app = among_many_drives();
        let _ = app.update(Message::StartWrite);
        let order = app.focus_order();
        let button = order.iter().position(|focus| *focus == Focus::Action);
        let before = button.and_then(|button| button.checked_sub(1));
        app.focus = before.map(|before| order[before].clone());
        assert!(app.focus.is_some(), "{order:?}");
        let (before, after) = scrolled_then(app, Size::new(width, height), Message::Nav(Nav::Next));
        assert!(before > 0.0, "{width}: {before}");
        assert_eq!(after, 0.0, "{width}");
    }
}

fn clicked_after(mut app: App, by: f32, message: Message, at: iced::Point) -> Vec<Message> {
    let mut renderer = headless();
    let mut ui = Window::build(app.view(), SMALLEST, Cache::default(), &mut renderer);
    let mut messages = Vec::new();
    let down = Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -by },
    });
    let inside = mouse::Cursor::Available(iced::Point::new(100.0, 400.0));
    let _ = ui.update(
        &[down],
        inside,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let still = Event::Mouse(mouse::Event::CursorMoved { position: at });
    let over = mouse::Cursor::Available(at);
    let _ = ui.update(
        &[still],
        over,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let cache = ui.into_cache();
    let _ = app.update(message);
    messages.clear();
    let mut ui = Window::build(app.view(), SMALLEST, cache, &mut renderer);
    let left = mouse::Button::Left;
    let press = Event::Mouse(mouse::Event::ButtonPressed(left));
    let release = Event::Mouse(mouse::Event::ButtonReleased(left));
    for event in [press, release] {
        let _ = ui.update(
            &[event],
            over,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
    }
    messages
}

#[test]
fn a_header_that_loses_a_line_turns_no_click_into_an_erasure() {
    for lang in super::narrow::LANGS {
        let without_tor = || {
            let mut app = draft(lang);
            let mut disks = app.disks.clone();
            let more = |i| disk(&format!("usb-{i}"), "/dev/sdc", "Key", Bus::Usb, vec![]);
            disks.extend((0..4).map(more));
            let _ = app.update(Message::Loaded(Ok(disks)));
            age_the_choice(&mut app);
            app.model.tor = None;
            app
        };
        let found = || Message::TorDetected(Some("socks5h://127.0.0.1:9050".to_owned()));
        let label = lang.pick("Settings", "Paramètres");
        let app = without_tor();
        let mut shown = super::narrow::window(&app, SMALLEST);
        let at = super::narrow::place(&mut shown, label).map(|bounds| bounds.center());
        let at = at.unwrap_or_default();
        for by in (0u16..800).step_by(6) {
            let messages = clicked_after(without_tor(), f32::from(by), found(), at);
            let erases = messages.iter().any(|m| matches!(m, Message::StartWrite));
            assert!(!erases, "{lang:?}, scrolled by {by}");
        }
    }
}

#[test]
fn the_button_of_a_draft_is_shown_and_not_the_panel_of_a_vault() {
    let mut app = among_many_drives();
    app.vault = VaultState::Finished {
        disk_id: "usb-9".to_owned(),
        outcome: Outcome::Failed {
            code: None,
            message: "the drive is full".to_owned(),
        },
    };
    let order = app.focus_order();
    let button = order.iter().position(|focus| *focus == Focus::Action);
    let before = button.and_then(|button| button.checked_sub(1));
    app.focus = before.map(|before| order[before].clone());
    let (before, after) = scrolled_then(app, SMALLEST, Message::Nav(Nav::Next));
    assert!(before > 0.0 && after > before, "{before} {after}");
}
