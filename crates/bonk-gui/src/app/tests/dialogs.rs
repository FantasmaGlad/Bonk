// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::vault::VaultAction;
use iced::{Color, Event, Rectangle, mouse};
use iced_test::core::{clipboard, renderer, renderer::Headless};
use iced_test::runtime::user_interface::Cache;

use super::fields::{Window, headless};
use super::languages::SMALLEST;
use super::narrow::{LANGS, button_in, natural, place, same, window};
use super::*;
use crate::theme::{colors, palette_tests::draw_with};

fn internal(lang: Lang) -> App {
    let mut app = app_on_internal_disk();
    app.model.lang = lang;
    let _ = app.update(Message::StartWrite);
    assert!(app.confirming_internal);
    freeze_the_countdown(&mut app);
    app
}

fn fills(app: &App, labels: [&str; 2]) -> [Color; 2] {
    let mut renderer = headless();
    let mut ui = Window::build(app.view(), SMALLEST, Cache::default(), &mut renderer);
    let away = mouse::Cursor::Unavailable;
    let _ = ui.update(
        &[Event::Window(iced::window::Event::RedrawRequested(
            Instant::now(),
        ))],
        away,
        &mut renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    let style = renderer::Style {
        text_color: colors().ink,
    };
    ui.draw(&mut renderer, &crate::theme::bonk(), &style, away);
    let (width, height) = (SMALLEST.width as u32, SMALLEST.height as u32);
    let drawn = renderer.screenshot(Size::new(width, height), 1.0, colors().paper);
    labels.map(|label| {
        let text = place(&mut window(app, SMALLEST), label).unwrap_or_default();
        let at = (text.center_y() as usize * width as usize + text.x as usize - 8) * 4;
        Color::from_rgb8(drawn[at], drawn[at + 1], drawn[at + 2])
    })
}

#[test]
fn giving_up_leads_and_the_erase_of_an_internal_disk_stands_back() {
    for palette in ["light", "dark", "incognito_light", "incognito_dark"] {
        draw_with(palette, || {
            let (give_up, erase) = ("Renoncer", "Effacer ce disque interne");
            let waiting = internal(Lang::Fr);
            let [_, held] = fills(&waiting, [give_up, &waiting.internal_button()]);
            let mut ready = waiting;
            age_the_choice(&mut ready);
            let [main, second] = fills(&ready, [give_up, erase]);
            let c = colors();
            assert_eq!(main, c.accent, "{palette}");
            assert_eq!(second, c.surface, "{palette}");
            assert_eq!(held, c.sunk, "{palette}");
        });
    }
}

fn holds(app: &App, lines: &[&str], buttons: &[&str]) {
    let whole = Rectangle::with_size(SMALLEST);
    let mut shown = window(app, SMALLEST);
    for line in lines {
        assert!(place(&mut shown, line).is_some(), "{line}");
    }
    for label in buttons {
        let size = place(&mut shown, label).unwrap_or_default().size();
        assert!(same(size, natural(app, label)), "{label}: {size:?}");
        assert!(button_in(&mut shown, label, whole), "{label}");
    }
}

#[test]
fn both_dialogs_fit_the_smallest_window() {
    for lang in LANGS {
        let app = internal(lang);
        let title = lang.pick("WARNING: INTERNAL DISK", "ATTENTION : DISQUE INTERNE");
        let give_up = lang.pick("Give up", "Renoncer");
        holds(&app, &[title], &[give_up, &app.internal_button()]);
        for action in [VaultAction::Prepare, VaultAction::Update] {
            let mut app = loaded(sample());
            app.model.lang = lang;
            app.vault = VaultState::Busy {
                disk_id: "usb-Kingston_DataTraveler_Ultimate_3.0_E0D55EA573DCF450E9A20AB1".into(),
                action,
                pid: Some(8),
                phase: Some(Phase::Write),
                done: 0,
                total: None,
                rate: 0.0,
            };
            let _ = app.update(Message::CloseRequested);
            let Some(dialog) = app.close_dialog() else {
                panic!("no dialog");
            };
            let choices = dialog.choices.map(|asked| [asked.keep_going, asked.cancel]);
            let buttons = choices.unwrap_or_else(|| panic!("no choice"));
            holds(&app, &[dialog.title, &dialog.text], &buttons);
        }
    }
}
