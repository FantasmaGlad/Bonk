// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::browse::DownloadState;
use bonk_ui::proxy::ProxyMessage;
use bonk_ui::settings::SettingsMessage;
use iced::{Point, Rectangle};
use iced_test::selector::Candidate;
use iced_test::simulator::click;

use super::desk::Desk;
use super::narrow::{
    KEY, LANGS, Opened, catalog, draft, finished, images, running, system, vault_busy,
    vault_confirming, vault_finished,
};
use super::*;

pub(super) const SIZES: [Size; 3] = [
    Size::new(480.0, 480.0),
    Size::new(700.0, 480.0),
    Size::new(960.0, 640.0),
];
const LARGE: Size = Size::new(1200.0, 2000.0);

pub(super) fn in_the_menu(lang: Lang) -> App {
    let mut app = draft(lang);
    let _ = app.update(Message::CatalogLoaded(Ok(menu::shelf())));
    app.menu_open = true;
    app
}

fn burning(lang: Lang) -> App {
    let mut app = burn::burner_chosen();
    app.model.lang = lang;
    app.advanced = true;
    app
}

pub(super) fn internal(lang: Lang) -> App {
    let mut app = app_on_internal_disk();
    app.model.lang = lang;
    let _ = app.update(Message::StartWrite);
    app
}

fn closing(lang: Lang) -> App {
    let mut app = running(lang);
    let _ = app.update(Message::CloseRequested);
    app
}

pub(super) fn not_a_vault(lang: Lang) -> App {
    let mut app = draft(lang);
    app.vault = VaultState::NotVault {
        disk_id: KEY.to_owned(),
    };
    app
}

fn vault_ready(lang: Lang) -> App {
    let mut app = draft(lang);
    app.vault = VaultState::Ready {
        disk_id: KEY.to_owned(),
        images: vec![("arch.iso".to_owned(), 1 << 30)],
    };
    app
}

fn downloading(lang: Lang) -> App {
    let mut app = system(lang);
    app.browse.download = Some(DownloadState::Running {
        id: "ubuntu-26.04-desktop-x86_64".to_owned(),
        pid: Some(9),
        step: None,
    });
    app
}

pub(super) fn with_a_proxy(lang: Lang) -> App {
    let mut app = draft(lang);
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    app.proxy.saved = bonk_net::ProxyAddress::parse("http://195.0.2.1:8080")
        .map_or(bonk_net::ProxySetting::None, bonk_net::ProxySetting::Saved);
    app
}

fn removing_the_proxy(lang: Lang) -> App {
    let mut app = with_a_proxy(lang);
    let _ = app.update(Message::Proxy(ProxyMessage::Remove));
    app
}

fn without_a_network(lang: Lang) -> App {
    let mut app = draft(lang);
    app.offline = true;
    app
}

const SCREENS: [(&str, Opened); 18] = [
    ("draft", draft),
    ("menu", in_the_menu),
    ("burner", burning),
    ("offline", without_a_network),
    ("internal disk", internal),
    ("closing", closing),
    ("running", running),
    ("finished", finished),
    ("not a vault", not_a_vault),
    ("confirming", vault_confirming),
    ("vault", vault_ready),
    ("vault busy", vault_busy),
    ("vault finished", vault_finished),
    ("library", images),
    ("catalog", catalog),
    ("system", downloading),
    ("settings", with_a_proxy),
    ("proxy removal", removing_the_proxy),
];

pub(super) fn whole(desk: &mut Desk) -> Result<Rectangle, String> {
    let Some(stop) = desk.stop() else {
        return Err("drawn nowhere".to_owned());
    };
    let (bounds, seen) = (stop.bounds(), stop.visible_bounds().unwrap_or_default());
    let inside = seen.intersection(&Rectangle::with_size(desk.size));
    let inside = inside.unwrap_or_default();
    let (width, height) = (bounds.width - inside.width, bounds.height - inside.height);
    if width < 1.0 && height < 1.0 {
        Ok(seen)
    } else {
        Err(format!("{bounds:?}, of which {inside:?} is seen"))
    }
}

fn walked(desk: &mut Desk) -> Result<Vec<Rectangle>, String> {
    desk.app.focus = None;
    let order = desk.app.focus_order();
    let mut seen = Vec::new();
    for expected in &order {
        desk.keys(&[Named::Tab]);
        seen.push(reached(desk, expected).map_err(|error| format!("Tab, {error}"))?);
    }
    for expected in order.iter().rev().skip(1) {
        desk.back();
        let _ = reached(desk, expected).map_err(|error| format!("Shift+Tab, {error}"))?;
    }
    Ok(seen)
}

fn reached(desk: &mut Desk, expected: &Focus) -> Result<Rectangle, String> {
    if desk.app.focus.as_ref() != Some(expected) {
        return Err(format!("{:?} instead of {expected:?}", desk.app.focus));
    }
    let seen = whole(desk).map_err(|error| format!("{expected:?}: {error}"))?;
    if desk.typing() != expected.is_field() {
        return Err(format!(
            "{expected:?}: a field is active: {}",
            desk.typing()
        ));
    }
    Ok(seen)
}

#[test]
fn each_stop_is_shown_whole_and_only_a_field_is_typed_in() {
    let mut found = Vec::new();
    for ((name, screen), size) in SCREENS.into_iter().flat_map(|s| SIZES.map(|z| (s, z))) {
        for lang in LANGS {
            if let Err(error) = walked(&mut Desk::new(screen(lang), size)) {
                found.push(format!("{name} {lang:?} {}: {error}", size.width));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

fn answers(app: &App, at: Point) -> bool {
    let mut shown = narrow::window(app, LARGE);
    shown.point_at(at);
    let _ = shown.simulate(click());
    shown
        .into_messages()
        .any(|message| !matches!(message, Message::MenuChose(_) | Message::OpenTorProject))
}

#[test]
fn every_button_every_list_and_every_field_is_a_stop() {
    let mut missing = Vec::new();
    for ((name, screen), lang) in SCREENS.into_iter().flat_map(|s| LANGS.map(|l| (s, l))) {
        let mut desk = Desk::new(screen(lang), LARGE);
        let places = desk.all(|candidate: Candidate<'_>| match candidate {
            Candidate::Text {
                content,
                visible_bounds,
                ..
            } => visible_bounds.map(|seen| (content.to_owned(), seen.center(), false)),
            Candidate::TextInput { visible_bounds, .. } => {
                visible_bounds.map(|seen| ("a field".to_owned(), seen.center(), true))
            }
            _ => None,
        });
        let lists: Vec<_> = places
            .iter()
            .filter(|(_, _, field)| *field)
            .flat_map(|(_, at, _)| (20..1180).step_by(40).map(|x| (x, at.y + 38.0)))
            .map(|(x, y)| ("a list".to_owned(), Point::new(x as f32, y), false))
            .collect();
        let stops = walked(&mut desk).unwrap_or_else(|error| panic!("{name}: {error}"));
        for (label, at, field) in places.into_iter().chain(lists) {
            if stops.iter().any(|stop| stop.contains(at)) {
                continue;
            }
            if field || answers(&screen(lang), at) {
                missing.push(format!("{name} {lang:?}: {label}"));
            }
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}
