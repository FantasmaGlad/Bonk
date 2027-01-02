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

fn among_many_drives() -> App {
    let many = (0..12).map(|i| disk(&format!("usb-{i}"), "/dev/sdb", "Key", Bus::Usb, vec![]));
    let mut app = loaded(many.collect());
    app.program = PathBuf::from("/does/not/exist");
    let _ = app.update(Message::Select("usb-3".to_owned()));
    let _ = app.update(Message::ImageInput("/tmp/x.img".to_owned()));
    age_the_choice(&mut app);
    app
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
