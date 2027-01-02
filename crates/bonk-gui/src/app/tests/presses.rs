// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::browse::DownloadState;
use bonk_ui::event::{Event, Outcome};
use bonk_ui::library::{LibraryMessage, Listing, parse};
use bonk_ui::settings::SettingsMessage;
use iced::Point;
use iced_test::selector::{Bounded, Candidate};
use iced_test::simulator::click;

use super::*;

const WIDTHS: [f32; 4] = [700.0, 1100.0, 1280.0, 1600.0];
const LANGS: [Lang; 2] = [Lang::En, Lang::Fr];

type Opened = fn(Lang) -> App;

fn window(app: &App, width: f32) -> Simulator<'_, Message> {
    let size = Size::new(width, 1400.0);
    Simulator::with_size(iced::Settings::default(), size, app.view())
}

fn click_in(app: &mut App, size: Size, point: Point) -> Option<Vec<Effect>> {
    let mut simulator = Simulator::with_size(iced::Settings::default(), size, app.view());
    simulator.point_at(point);
    let _ = simulator.simulate(click());
    let messages: Vec<Message> = simulator.into_messages().collect();
    let pressed = !messages.is_empty();
    let effects = messages
        .into_iter()
        .flat_map(|message| app.model.update(message))
        .collect();
    pressed.then_some(effects)
}

fn click_at(app: &mut App, width: f32, point: Point) -> Option<Vec<Effect>> {
    click_in(app, Size::new(width, 1400.0), point)
}

fn centre_of(app: &App, width: f32, label: &str) -> Option<Point> {
    let found = window(app, width).find(label).ok()?;
    Bounded::visible_bounds(&found).map(|bounds| bounds.center())
}

fn texts(app: &App, width: f32) -> Vec<Point> {
    let mut points = Vec::new();
    let _ = window(app, width).find(|candidate: Candidate<'_>| -> Option<()> {
        if let Candidate::Text {
            visible_bounds: Some(bounds),
            ..
        } = candidate
        {
            points.push(bounds.center());
        }
        None
    });
    points
}

fn destroys(effect: &Effect) -> bool {
    match effect {
        Effect::StartWrite(_) | Effect::RemoveKept(_) | Effect::SaveProxy(None) => true,
        Effect::RunVault(args) => args[1] != "list",
        _ => false,
    }
}

fn settle(app: &mut App, effects: &[Effect]) {
    for effect in effects {
        if let Effect::RemoveKept(sha256) = effect {
            let mut left = app.kept().to_vec();
            left.retain(|kept| &kept.sha256 != sha256);
            let _ = app.update(Message::Library(LibraryMessage::Removed(Ok(()))));
            let _ = app.update(Message::Library(LibraryMessage::Listed(Ok(left))));
        }
    }
}

fn with_an_old_choice(lang: Lang) -> App {
    let mut app = app_with_panel();
    app.model.lang = lang;
    let _ = app.update(Message::ImageInput("/cache/images/aa/a.iso".to_owned()));
    age_the_choice(&mut app);
    app
}

fn without_a_vault(lang: Lang) -> App {
    let mut app = with_an_old_choice(lang);
    let _ = app.update(Message::Vault(VaultMessage::Open));
    let _ = app.update(Message::Vault(VaultMessage::Event(
        transfer::Event::Finished(Outcome::Failed {
            code: Some("E7003".to_owned()),
            message: "no vault".to_owned(),
        }),
    )));
    app
}

#[test]
fn a_double_click_on_prepare_erases_nothing() {
    for lang in LANGS {
        let prepare = bonk_ui::vault::VaultWords::new(lang).prepare;
        for width in WIDTHS {
            let mut app = without_a_vault(lang);
            let point = centre_of(&app, width, prepare).unwrap_or_default();
            let first = click_at(&mut app, width, point);
            assert_eq!(first, Some(Vec::new()), "{lang:?} {width}");
            assert!(app.vault_confirmation().is_some(), "{lang:?} {width}");
            let second = click_at(&mut app, width, point).unwrap_or_default();
            assert_eq!(second, [], "{lang:?} {width}");
        }
    }
}

fn details_open(lang: Lang) -> App {
    let mut app = with_an_old_choice(lang);
    app.details = true;
    app
}

fn options_open(lang: Lang) -> App {
    let mut app = with_an_old_choice(lang);
    app.advanced = true;
    app
}

fn on_an_internal_disk(lang: Lang) -> App {
    let mut app = panel::app_on_internal_disk();
    app.model.lang = lang;
    app
}

fn internal_vault(lang: Lang) -> App {
    let mut app = on_an_internal_disk(lang);
    app.vault = VaultState::Ready {
        disk_id: "sata-x".to_owned(),
        images: Vec::new(),
    };
    app
}

fn burning(lang: Lang) -> App {
    let mut app = burn::burner_chosen();
    app.model.lang = lang;
    let _ = app.update(Message::ImageInput("/tmp/x.iso".to_owned()));
    app.burn.erase = true;
    age_the_choice(&mut app);
    app
}

fn in_the_library(lang: Lang) -> App {
    let mut app = with_an_old_choice(lang);
    let _ = app.update(Message::Library(LibraryMessage::Open));
    let listing = br#"{"directory":"/cache","entries":[
        {"name":"a.iso","sha256":"aa","bytes":5,"partial":false,"modified":300},
        {"name":"b.iso","sha256":"bb","bytes":5,"partial":false,"modified":200},
        {"name":"c.iso","sha256":"cc","bytes":5,"partial":false,"modified":100}]}"#;
    app.library.listing = parse(listing).map_or_else(Listing::Failed, Listing::Ready);
    app
}

fn with_an_image_of_the_catalog(lang: Lang) -> App {
    let mut app = menu::app_with_menu();
    app.model.lang = lang;
    let _ = app.update(Message::ImageInput("https://u/26.iso".to_owned()));
    let _ = app.update(Message::HashInput("a".repeat(64)));
    age_the_choice(&mut app);
    app
}

fn in_the_menu(lang: Lang) -> App {
    let mut app = with_an_image_of_the_catalog(lang);
    app.menu_open = true;
    app
}

fn in_the_catalog(lang: Lang) -> App {
    let mut app = with_an_image_of_the_catalog(lang);
    let _ = app.update(Message::Browse(BrowseMessage::Open));
    let _ = app.update(Message::Browse(BrowseMessage::OpenSystem(
        "Ubuntu".to_owned(),
    )));
    app
}

fn in_the_settings(lang: Lang) -> App {
    let mut app = with_an_old_choice(lang);
    let address = bonk_net::ProxyAddress::parse("http://192.0.2.1:3128");
    app.proxy.saved = address.map_or_else(
        |error| bonk_net::ProxySetting::Unusable(error.to_string()),
        bonk_net::ProxySetting::Saved,
    );
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    app
}

fn beside_a_finished_vault(lang: Lang) -> App {
    let mut app = with_an_old_choice(lang);
    app.vault = VaultState::Finished {
        disk_id: "usb-gone".to_owned(),
        outcome: Outcome::Failed {
            code: Some("E4001".to_owned()),
            message: "the drive was unplugged during the write ".repeat(40),
        },
    };
    app
}

fn confirming(lang: Lang) -> App {
    let mut app = without_a_vault(lang);
    let _ = app.update(Message::Vault(VaultMessage::Prepare));
    age_the_question(&mut app);
    app
}

#[test]
fn no_second_click_at_the_same_point_erases_removes_or_burns() {
    let screens: [(&str, Opened); 14] = [
        ("draft", with_an_old_choice),
        ("details", details_open),
        ("options", options_open),
        ("internal disk", on_an_internal_disk),
        ("vault of an internal disk", internal_vault),
        ("no vault", without_a_vault),
        ("confirming", confirming),
        ("burner", burning),
        ("library", in_the_library),
        ("catalog image", with_an_image_of_the_catalog),
        ("menu", in_the_menu),
        ("catalog", in_the_catalog),
        ("settings", in_the_settings),
        ("finished vault", beside_a_finished_vault),
    ];
    let mut found = Vec::new();
    for (name, screen) in screens {
        for (lang, width) in LANGS.into_iter().flat_map(|l| WIDTHS.map(|w| (l, w))) {
            for point in texts(&screen(lang), width) {
                let mut app = screen(lang);
                let Some(first) = click_at(&mut app, width, point) else {
                    continue;
                };
                settle(&mut app, &first);
                let second = click_at(&mut app, width, point).unwrap_or_default();
                if second.iter().any(destroys) {
                    found.push(format!("{name} {lang:?} {width} {point:?}: {second:?}"));
                }
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_drive_plugged_in_just_before_a_click_writes_no_other() {
    let key = |id: &str| disk(id, &format!("/dev/{id}"), "Test key", Bus::Usb, Vec::new());
    let listed = |ids: &[&str]| Message::Loaded(Ok(ids.iter().map(|id| key(id)).collect()));
    for (lang, width) in LANGS
        .into_iter()
        .flat_map(|l| [500.0, 700.0].map(|w| (l, w)))
    {
        let opened = || {
            let mut app = with_an_old_choice(lang);
            let _ = app.update(listed(&["b", "c"]));
            let _ = app.update(Message::Select("b".to_owned()));
            let _ = app.update(Message::ImageInput("/cache/a.iso".to_owned()));
            age_the_choice(&mut app);
            app
        };
        let arrived = || {
            let mut app = opened();
            let _ = app.update(listed(&["a", "b", "c"]));
            app
        };
        for point in texts(&arrived(), width) {
            let mut app = arrived();
            let effects = click_at(&mut app, width, point).unwrap_or_default();
            assert!(!effects.iter().any(destroys), "{lang:?} {width} {point:?}");
        }
        let written = texts(&opened(), width).into_iter().any(|point| {
            let effects = click_at(&mut opened(), width, point);
            effects.unwrap_or_default().iter().any(destroys)
        });
        assert!(written, "the button answers once the list is still");
    }
}

fn closing_over(screen: Opened, lang: Lang) -> App {
    let mut app = screen(lang);
    app.browse.download = Some(DownloadState::Running {
        id: "debian-13".to_owned(),
        pid: Some(9),
        step: None,
    });
    let _ = app.update(Message::CloseRequested);
    app
}

#[test]
fn the_question_of_a_closing_window_hides_no_erasure() {
    let screens: [Opened; 5] = [
        with_an_old_choice,
        details_open,
        with_an_image_of_the_catalog,
        confirming,
        burning,
    ];
    let ended = || {
        let outcome = Outcome::Failed {
            code: None,
            message: "the server closed the connection".to_owned(),
        };
        Message::Browse(BrowseMessage::DownloadEvent(Event::Finished(outcome)))
    };
    let heights = (600u16..=1100).step_by(20).map(f32::from);
    let sizes: Vec<Size> = [640.0, 1280.0]
        .into_iter()
        .flat_map(|width| heights.clone().map(move |height| Size::new(width, height)))
        .collect();
    for (screen, lang) in screens.into_iter().flat_map(|s| LANGS.map(|l| (s, l))) {
        for size in &sizes {
            let mut app = closing_over(screen, lang);
            let label = lang.pick("Keep going", "Continuer");
            let mut shown = Simulator::with_size(iced::Settings::default(), *size, app.view());
            let found = shown.find(label).ok();
            let bounds = found.and_then(|found| Bounded::visible_bounds(&found));
            let point = bounds.map(|bounds| bounds.center()).unwrap_or_default();
            drop(shown);
            let first = click_in(&mut app, *size, point);
            assert!(first.is_some(), "{label} at {size:?}");
            let second = click_in(&mut app, *size, point).unwrap_or_default();
            assert!(!second.iter().any(destroys), "{lang:?} {size:?}");

            let mut app = closing_over(screen, lang);
            let _ = app.update(ended());
            let only = click_in(&mut app, *size, point).unwrap_or_default();
            assert!(!only.iter().any(destroys), "{lang:?} {size:?}, ended");
        }
    }
}

#[test]
fn a_button_that_just_moved_ignores_the_click_of_another() {
    let listed = |ids: &[&str]| {
        let key = |id: &&str| disk(id, &format!("/dev/{id}"), "Test key", Bus::Usb, Vec::new());
        Message::Loaded(Ok(ids.iter().map(key).collect()))
    };
    for (lang, width) in LANGS
        .into_iter()
        .flat_map(|l| [500.0, 700.0].map(|w| (l, w)))
    {
        let still = || {
            let mut app = with_an_old_choice(lang);
            app.model.tor = Some("127.0.0.1:9050".to_owned());
            let _ = app.update(listed(&["b", "c"]));
            let _ = app.update(Message::Select("b".to_owned()));
            let _ = app.update(Message::ImageInput("/cache/a.iso".to_owned()));
            age_the_choice(&mut app);
            app
        };
        let moved = || {
            let mut app = still();
            let _ = click_at(&mut app, width, Point::new(1.0, 1399.0));
            app.model.tor = None;
            app
        };
        let writes = |mut app: App, point| {
            let effects = click_at(&mut app, width, point).unwrap_or_default();
            effects.iter().any(destroys)
        };
        let points = texts(&moved(), width);
        for point in &points {
            let meant = writes(still(), *point);
            assert!(
                meant || !writes(moved(), *point),
                "{lang:?} {width} {point:?}"
            );
        }
        let written = points.into_iter().any(|point| {
            let mut app = moved();
            let _ = click_at(&mut app, width, Point::new(1.0, 1399.0));
            app.erase.age();
            writes(app, point)
        });
        assert!(written, "the button answers once it is still");
    }
}
