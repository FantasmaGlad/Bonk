// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::browse::BrowseMessage;
use bonk_ui::settings::SettingsMessage;
use bonk_ui::stop::Job;
use bonk_ui::vault::VaultAction;
use iced::{Event, Point, Rectangle, mouse};
use iced_test::selector::Candidate;

use super::languages::SMALLEST;
use super::*;

pub(super) const LANGS: [Lang; 2] = [Lang::En, Lang::Fr];
const LARGER: [f32; 3] = [640.0, 900.0, 1280.0];
pub(super) const KEY: &str = "usb-Kingston_DataTraveler_Ultimate_3.0_E0D55EA573DCF450E9A20AB1-0:0";
const IMAGE: &str = "https://cdimage.debian.org/debian-cd/current-live/amd64/iso-hybrid/debian-live-13.1.0-amd64-standard.iso";

pub(super) fn window(app: &App, size: Size) -> Simulator<'_, Message> {
    let mono = include_bytes!("../../../assets/fonts/FiraMono-Regular.ttf");
    let settings = iced::Settings {
        fonts: vec![mono.as_slice().into()],
        ..iced::Settings::default()
    };
    Simulator::with_size(settings, size, app.view())
}

fn pane(shown: &mut Simulator<'_, Message>) -> Rectangle {
    let found = shown.find(|candidate: Candidate<'_>| match candidate {
        Candidate::Scrollable { visible_bounds, .. } => visible_bounds,
        _ => None,
    });
    found.unwrap_or_default()
}

pub(super) fn place(shown: &mut Simulator<'_, Message>, label: &str) -> Option<Rectangle> {
    let found = shown.find(label).ok()?;
    let seen = found.visible_bounds()?;
    let whole = found.bounds().size();
    let cut = (whole.width - seen.width).abs() > 0.01 || (whole.height - seen.height).abs() > 0.01;
    (!cut).then_some(seen)
}

pub(super) fn button_in(shown: &mut Simulator<'_, Message>, label: &str, area: Rectangle) -> bool {
    place(shown, label).is_some_and(|text| {
        text.y - 6.0 >= area.y
            && text.y + text.height + 6.0 <= area.y + area.height
            && text.x - 14.0 >= area.x
            && text.x + text.width + 14.0 <= area.x + area.width
    })
}

pub(super) fn natural(app: &App, label: &str) -> Size {
    let found = window(app, Size::new(1280.0, 4000.0)).find(label);
    found.map_or(Size::ZERO, |found| found.bounds().size())
}

pub(super) fn same(a: Size, b: Size) -> bool {
    (a.width - b.width).abs() < 0.01 && (a.height - b.height).abs() < 0.01
}

fn reached(app: &App, label: &str) -> Result<(), String> {
    let mut shown = window(app, SMALLEST);
    let area = pane(&mut shown);
    shown.point_at(area.center());
    let down = Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -10.0 },
    });
    let full = natural(app, label);
    for _ in 0..300 {
        let whole = place(&mut shown, label).is_some_and(|text| same(text.size(), full));
        if whole && button_in(&mut shown, label, area) {
            return Ok(());
        }
        let _ = shown.simulate([down.clone()]);
    }
    Err(format!("{label}: never whole in {area:?}"))
}

pub(super) fn draft(lang: Lang) -> App {
    let mut app = App {
        program: PathBuf::from("/does/not/exist"),
        ..App::default()
    };
    app.model.lang = lang;
    let model = "Kingston DataTraveler Ultimate 3.0 G3";
    let key = disk(KEY, "/dev/sdb", model, Bus::Usb, vec![]);
    for message in [
        Message::Loaded(Ok(vec![key])),
        Message::TorDetected(Some("socks5h://127.0.0.1:9050".to_owned())),
        Message::Select(KEY.to_owned()),
        Message::ImageInput(IMAGE.to_owned()),
        Message::HashInput("a".repeat(64)),
    ] {
        let _ = app.update(message);
    }
    app.advanced = true;
    age_the_choice(&mut app);
    app
}

pub(super) fn running(lang: Lang) -> App {
    let mut app = draft(lang);
    let _ = app.update(Message::StartWrite);
    assert!(matches!(app.write, WriteState::Running { .. }));
    app
}

pub(super) fn failed() -> transfer::Event {
    transfer::Event::Finished(Outcome::Failed {
        code: Some("E4001".to_owned()),
        message: "the drive was unplugged during the write".to_owned(),
    })
}

pub(super) fn finished(lang: Lang) -> App {
    let mut app = running(lang);
    let _ = app.update(Message::Write(failed()));
    app
}

pub(super) fn vault_confirming(lang: Lang) -> App {
    let mut app = draft(lang);
    app.vault = VaultState::NotVault {
        disk_id: KEY.to_owned(),
    };
    let _ = app.update(Message::Vault(VaultMessage::Prepare));
    age_the_question(&mut app);
    app
}

pub(super) fn vault_busy(lang: Lang) -> App {
    let mut app = vault_confirming(lang);
    let _ = app.update(Message::Vault(VaultMessage::Confirm));
    let busy = VaultAction::Prepare;
    assert!(matches!(&app.vault, VaultState::Busy { action, .. } if *action == busy));
    app
}

pub(super) fn vault_finished(lang: Lang) -> App {
    let mut app = vault_busy(lang);
    let _ = app.update(Message::Vault(VaultMessage::Event(failed())));
    app
}

fn without_detection(lang: Lang) -> App {
    let mut app = running(lang);
    let _ = app.update(Message::Loaded(Err("udev database not found".to_owned())));
    app
}

pub(super) type Opened = fn(Lang) -> App;

const MAIN: [Opened; 7] = [
    draft,
    running,
    finished,
    vault_confirming,
    vault_busy,
    vault_finished,
    without_detection,
];

fn route(app: &App) -> String {
    let lock = app.incognito_lock().map(|lock| format!(". {lock}"));
    app.route_line() + &lock.unwrap_or_default()
}

#[test]
fn the_smallest_window_shows_the_whole_header() {
    let screens = MAIN.into_iter().flat_map(|s| LANGS.map(|l| (s, l)));
    for ((screen, lang), tor) in screens.flat_map(|s| [(s, true), (s, false)]) {
        let mut app = screen(lang);
        app.model.tor = app.model.tor.take().filter(|_| tor);
        let mut shown = window(&app, SMALLEST);
        let lines = ["BONK", &app.status_line(app.entries().len()), &route(&app)];
        let mut bottom = 0.0;
        for line in lines {
            let Some(text) = place(&mut shown, line) else {
                panic!("{line}: cut or without any width");
            };
            assert!(text.y >= bottom, "{line}");
            assert!(text.height <= 40.0, "{line}: {text:?}");
            bottom = text.y + text.height;
        }
        for (en, fr) in [
            ("Catalog", "Catalogue"),
            ("Library", "Bibliothèque"),
            ("Settings", "Paramètres"),
        ] {
            let label = lang.pick(en, fr);
            let text = place(&mut shown, label).unwrap_or_default();
            let full = natural(&app, label);
            assert!(same(text.size(), full), "{label}: {text:?} of {full:?}");
            assert!(text.y >= bottom, "{label} is beside the title");
            let whole = Rectangle::with_size(SMALLEST);
            assert!(button_in(&mut shown, label, whole), "{label}");
        }
    }
}

#[test]
fn the_smallest_window_reaches_each_button_of_the_active_panel() {
    for lang in LANGS {
        let erase = lang.pick("Write and erase this disk", "Écrire et effacer ce disque");
        let cancel = lang.pick("Cancel", "Annuler");
        let prepare = lang.pick("Erase and prepare", "Effacer et préparer");
        let cases: [(Opened, &str); 8] = [
            (draft, erase),
            (running, cancel),
            (finished, lang.pick("Close", "Fermer")),
            (vault_confirming, prepare),
            (vault_confirming, cancel),
            (vault_busy, cancel),
            (vault_finished, "OK"),
            (without_detection, cancel),
        ];
        for (at, (screen, label)) in cases.into_iter().enumerate() {
            assert_eq!(reached(&screen(lang), label), Ok(()), "{lang:?} {at}");
        }
        let mut stopping = running(lang);
        let _ = stopping.update(Message::CancelWrite);
        let label = stopping.cancel_label(Job::Write);
        assert_eq!(reached(&stopping, label), Ok(()), "{lang:?}");
    }
}

pub(super) fn catalog(lang: Lang) -> App {
    let mut app = draft(lang);
    let _ = app.update(Message::CatalogLoaded(Ok(menu::shelf())));
    let _ = app.update(Message::Browse(BrowseMessage::Open));
    app
}

pub(super) fn system(lang: Lang) -> App {
    let mut app = catalog(lang);
    let _ = app.update(Message::Browse(BrowseMessage::OpenSystem(
        "Ubuntu".to_owned(),
    )));
    app
}

pub(super) fn images(lang: Lang) -> App {
    let mut app = with_one_image();
    app.model.lang = lang;
    app
}

fn settings(lang: Lang) -> App {
    let mut app = draft(lang);
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    app
}

fn under_the_scrollbar(app: &App, size: Size) -> usize {
    let mut shown = window(app, size);
    let area = pane(&mut shown);
    let edge = area.x + area.width - 16.0;
    let mut boxes = 0;
    let _ = shown.find(|candidate: Candidate<'_>| -> Option<()> {
        if let Candidate::Container { bounds, .. } = candidate {
            let inside = bounds.y >= area.y && bounds.x >= area.x && bounds.x < edge;
            boxes += usize::from(inside && bounds.x + bounds.width > edge + 0.01);
        }
        None
    });
    boxes
}

#[test]
fn narrow_the_scrollbar_covers_no_content() {
    for (screen, lang) in [draft, catalog, system, images, settings]
        .into_iter()
        .flat_map(|screen| LANGS.map(|lang| (screen, lang)))
    {
        let app = screen(lang);
        let covered = under_the_scrollbar(&app, SMALLEST);
        assert_eq!(covered, 1, "{:?}: only the content itself", app.screen);
    }
}

fn filters(app: &App, width: f32) -> Vec<usize> {
    let size = Size::new(width, 480.0);
    let mut shown = window(app, size);
    let search = shown.find(|candidate: Candidate<'_>| match candidate {
        Candidate::TextInput { bounds, .. } => Some(bounds.center_y()),
        _ => None,
    });
    let first = search.unwrap_or_default() + 38.0;
    let bottom = pane(&mut shown).y;
    let mut lists = Vec::new();
    let rows = (0..8).map(|row| first + 35.0 * row as f32);
    for y in rows.take_while(|y| *y < bottom) {
        let mut before = false;
        for x in (20..width as u16 - 20).step_by(4) {
            let mut shown = window(app, size);
            shown.point_at(Point::new(f32::from(x), y));
            let _ = shown.simulate(iced_test::simulator::click());
            let opened = shown
                .into_messages()
                .any(|message| matches!(message, Message::FilterOpened));
            match (opened, before) {
                (true, false) => lists.push(1),
                (true, true) => *lists.last_mut().unwrap_or(&mut 0) += 1,
                _ => {}
            }
            before = opened;
        }
    }
    lists
}

#[test]
fn the_smallest_window_keeps_every_filter_of_the_catalog_whole() {
    for lang in LANGS {
        let app = catalog(lang);
        let (small, large) = (filters(&app, 480.0), filters(&app, 1280.0));
        assert_eq!(small.len(), large.len(), "{lang:?} {small:?} {large:?}");
        for (small, large) in small.iter().zip(&large) {
            assert!(small.abs_diff(*large) <= 1, "{lang:?} {small} {large}");
        }
    }
}

#[test]
fn from_640_the_header_the_command_and_the_cards_keep_their_place() {
    for (screen, lang) in MAIN.into_iter().flat_map(|s| LANGS.map(|l| (s, l))) {
        let app = screen(lang);
        for width in LARGER {
            let size = Size::new(width, 640.0);
            let mut shown = window(&app, size);
            let title = place(&mut shown, "BONK").unwrap_or_default();
            let route = place(&mut shown, &route(&app)).unwrap_or_default();
            let settings = lang.pick("Settings", "Paramètres");
            let button = place(&mut shown, settings).unwrap_or_default();
            assert!(button.x + button.width + 21.0 > width - 20.0, "{width}");
            let middle = button.center_y();
            assert!((title.y..route.y + route.height).contains(&middle));
            let copy = place(&mut shown, lang.pick("Copy", "Copier")).unwrap_or_default();
            let area = pane(&mut shown);
            assert!(copy.y > area.y + area.height, "{width}: outside the list");
        }
    }
    for (lang, width) in LANGS.into_iter().flat_map(|l| LARGER.map(|w| (l, w))) {
        let covered = under_the_scrollbar(&draft(lang), Size::new(width, 640.0));
        assert!(covered > 1, "{width}: the cards fill the list");
    }
}
