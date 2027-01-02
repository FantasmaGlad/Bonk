// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::settings::SettingsMessage;
use bonk_ui::vault::VaultButton;
use iced::{Point, Rectangle, event::Status};
use iced_test::selector::Candidate;

use super::desk::Desk;
use super::languages::SMALLEST;
use super::narrow::{LANGS, Opened, draft, place, vault_confirming, window};
use super::stops::{SIZES, in_the_menu, internal, with_a_proxy};
use super::*;
use crate::app::reveal::MARKED;
use crate::theme::colors;

fn walk_to(desk: &mut Desk, focus: &Focus) {
    for _ in 0..=desk.app.focus_order().len() {
        if desk.app.focus.as_ref() == Some(focus) {
            return;
        }
        desk.keys(&[Named::Tab]);
    }
    panic!("{focus:?} is not a stop");
}

fn field(desk: &mut Desk, name: &'static str) -> Point {
    let found = desk.find(move |candidate: Candidate<'_>| match candidate {
        Candidate::TextInput {
            id, visible_bounds, ..
        } if id == Some(&name.into()) => visible_bounds,
        _ => None,
    });
    found.map(|bounds| bounds.center()).unwrap_or_default()
}

#[test]
fn a_field_reached_by_tab_takes_what_is_typed_and_tab_leaves_it() {
    let mut desk = Desk::new(with_a_proxy(Lang::En), SMALLEST);
    walk_to(&mut desk, &Focus::ProxyAddress);
    for letter in ["a", "b", "c"] {
        assert_eq!(desk.type_in(letter), Status::Captured);
        desk.keys(&[Named::Tab]);
    }
    let form = &desk.app.proxy;
    let typed = [&form.address, &form.user, form.password.expose()];
    assert_eq!(typed, ["a", "b", "c"]);
    assert_eq!(desk.app.focus, Some(Focus::ProxyTest));
    assert_eq!(desk.type_in("d"), Status::Ignored);
    desk.back();
    assert_eq!(desk.app.focus, Some(Focus::ProxyPassword));
    assert_eq!(desk.type_in("d"), Status::Captured);
    assert_eq!(desk.app.proxy.password.expose(), "cd");
}

#[test]
fn tab_goes_on_from_the_field_that_was_clicked() {
    for (back, expected) in [(false, Focus::Raw), (true, Focus::Browse)] {
        let mut desk = Desk::new(draft(Lang::En), Size::new(1200.0, 1200.0));
        desk.app.focus = Some(Focus::Mbr);
        let hash = field(&mut desk, "hash");
        desk.click(hash);
        assert_eq!(desk.app.focus, Some(Focus::Hash));
        if back {
            desk.back();
        } else {
            desk.keys(&[Named::Tab]);
        }
        assert_eq!(desk.app.focus, Some(expected));
        assert!(!desk.typing());
    }
}

#[test]
fn the_ring_shows_for_the_keys_and_hides_for_the_mouse() {
    let mut desk = Desk::new(draft(Lang::En), Size::new(1200.0, 1200.0));
    walk_to(&mut desk, &Focus::Details);
    assert!(desk.stop().is_some());
    let card = desk.place("Kingston DataTraveler Ultimate 3.0 G3");
    desk.click(card.unwrap_or_default().center());
    assert!(matches!(desk.app.focus, Some(Focus::Disk(_))));
    assert!(desk.stop().is_none(), "a click draws no ring");
    desk.keys(&[Named::Tab]);
    assert_eq!(desk.app.focus, Some(Focus::Copy), "deselected, it is next");
    assert!(desk.stop().is_some());
}

#[test]
fn the_image_marked_by_the_arrows_is_shown() {
    for size in SIZES {
        let mut app = in_the_menu(Lang::En);
        let _ = app.update(Message::CatalogLoaded(Ok(catalog::Shelf {
            systems: (0..8).flat_map(|_| menu::catalog_versions()).collect(),
            ..menu::shelf()
        })));
        let mut desk = Desk::new(app, size);
        walk_to(&mut desk, &Focus::Menu);
        let down = vec![Named::ArrowDown; 15];
        for key in down.into_iter().chain([Named::ArrowUp; 15]) {
            desk.keys(&[key]);
            let marked = desk.find(iced_test::selector::id(MARKED));
            let marked = marked.unwrap_or_else(|| panic!("nothing is marked"));
            let seen = marked.visible_bounds().unwrap_or_default();
            let cut = marked.bounds().height - seen.height;
            assert!(cut < 1.0, "{size:?} {key:?}: {marked:?}");
        }
        assert_eq!(desk.app.focus, Some(Focus::Menu));
    }
}

#[test]
fn the_arrows_show_each_drive_and_each_language() {
    let mut languages = with_a_proxy(Lang::En);
    let _ = languages.update(Message::Settings(SettingsMessage::ToggleLanguages));
    for (app, size) in [
        (arrival::among_many_drives(), SIZES[2]),
        (languages, SMALLEST),
    ] {
        let mut desk = Desk::new(app, size);
        let _ = desk.key(Named::ArrowUp);
        for key in [[Named::ArrowDown; 12], [Named::ArrowUp; 12]].concat() {
            desk.keys(&[key]);
            assert_eq!(
                stops::whole(&mut desk).map(drop),
                Ok(()),
                "{:?}",
                desk.app.focus
            );
        }
    }
}

#[test]
fn a_dialog_leaves_the_page_behind_it_in_place() {
    for size in SIZES {
        let mut desk = Desk::new(internal(Lang::Fr), size);
        desk.app.confirming_internal = false;
        desk.wheel(60.0, Point::new(100.0, size.height * 0.6));
        desk.app.confirming_internal = true;
        let before = desk.offset();
        desk.keys(&[Named::Tab, Named::Tab, Named::Tab]);
        assert_eq!(desk.offset(), before, "{size:?}");
        desk.keys(&[Named::Escape]);
        assert!(!desk.app.confirming_internal);
    }
}

#[test]
fn the_copy_button_below_the_page_leaves_it_in_place() {
    for (screen, offset) in [(Focus::Details, false), (Focus::Action, true)] {
        let mut desk = Desk::new(draft(Lang::Fr), SIZES[1]);
        walk_to(&mut desk, &screen);
        let before = desk.offset();
        assert_eq!(before > 0.0, offset);
        desk.app.focus = Some(Focus::Action);
        desk.keys(&[Named::Tab]);
        assert_eq!(desk.app.focus, Some(Focus::Copy));
        assert_eq!(desk.offset(), before);
    }
}

#[test]
fn a_page_moved_by_the_keys_turns_no_click_into_an_erasure() {
    let screens: [(Opened, [&str; 2]); 2] = [
        (
            draft,
            ["Write and erase this disk", "Écrire et effacer ce disque"],
        ),
        (
            vault_confirming,
            ["Erase and prepare", "Effacer et préparer"],
        ),
    ];
    let erases = |desk: &mut Desk, at: Point| {
        let answer = desk.answer(at);
        answer.iter().any(|message| {
            matches!(
                message,
                Message::StartWrite | Message::Vault(VaultMessage::Confirm)
            )
        })
    };
    for ((screen, labels), size) in screens.into_iter().flat_map(|s| SIZES.map(|z| (s, z))) {
        let mut moves = 0;
        for lang in LANGS {
            let label = lang.pick(labels[0], labels[1]);
            let mut desk = Desk::new(screen(lang), size);
            let mut was = desk.place(label);
            for _ in 0..desk.app.focus_order().len() * 2 {
                desk.keys(&[Named::Tab]);
                let now = desk.place(label);
                if let Some(seen) = now.filter(|_| now != was) {
                    moves += 1;
                    let at = seen.center();
                    assert!(!erases(&mut desk, at), "{label} {size:?}");
                    desk.app.erase.age();
                    desk.app.erase_vault.age();
                    assert!(erases(&mut desk, at), "{label}: once it is still");
                }
                was = now;
            }
        }
        assert!(moves > 0 || size.width > 900.0, "{labels:?} {size:?}");
    }
}

#[test]
fn enter_after_an_image_chosen_with_the_mouse_first_shows_the_button() {
    let mut app = in_the_menu(Lang::En);
    app.advanced = false;
    let mut desk = Desk::new(app, Size::new(1200.0, 1200.0));
    let row = desk.place("Ubuntu 24.04.5 desktop LTS");
    desk.click(row.unwrap_or_default().center());
    assert_eq!(desk.app.focus, Some(Focus::Action));
    age_the_choice(&mut desk.app);
    assert!(desk.stop().is_none());
    desk.keys(&[Named::Enter]);
    assert!(matches!(desk.app.write, WriteState::Draft { .. }));
    assert!(
        desk.stop().is_some(),
        "the button that erases is shown first"
    );
    desk.keys(&[Named::Enter]);
    assert!(!matches!(desk.app.write, WriteState::Draft { .. }));
}

#[test]
fn copied_takes_the_place_of_copy_without_moving_anything() {
    for (lang, size) in LANGS.into_iter().flat_map(|l| SIZES.map(|s| (l, s))) {
        let mut desk = Desk::new(draft(lang), size);
        walk_to(&mut desk, &Focus::Copy);
        let before = desk.stop().map(|stop| stop.bounds());
        let (copy, copied) = (lang.pick("Copy", "Copier"), lang.pick("Copied", "Copié"));
        let line = desk.place(copy).unwrap_or_default().height;
        desk.keys(&[Named::Enter]);
        assert_eq!(desk.place(copy), None);
        let shown = desk.place(copied).unwrap_or_default();
        assert_eq!(shown.height, line, "{copied}: on one line");
        assert!(before.is_some() && desk.stop().map(|stop| stop.bounds()) == before);
        desk.app.copied = Instant::now().checked_sub(Duration::from_secs(2));
        desk.send(Message::Clock);
        assert!(desk.place(copied).is_none() && desk.place(copy).is_some());
    }
}

#[test]
fn a_long_command_never_goes_under_the_copy_button() {
    let app = draft(Lang::Fr);
    let _ = place(&mut window(&app, SMALLEST), "BONK");
    let mut desk = Desk::new(app, SMALLEST);
    walk_to(&mut desk, &Focus::Copy);
    let copy = desk.stop().and_then(|stop| stop.visible_bounds());
    let copy: Rectangle = copy.unwrap_or_default();
    desk.app.focus = None;
    let picture = desk.picture();
    let written = |x: f32| {
        let column = x as usize;
        let rows = (copy.y as usize - 30)..(copy.y + copy.height) as usize;
        rows.filter(|row| picture[row * SMALLEST.width as usize + column] != colors().paper)
            .count()
    };
    assert!(written(copy.x - 30.0) > 0, "the command reaches the button");
    for x in 0..6 {
        assert_eq!(written(copy.x - 6.0 + x as f32), 0, "{x}: {copy:?}");
    }
}

#[test]
fn keys_alone_reach_the_question_of_a_vault_on_its_safe_button() {
    let mut desk = Desk::new(stops::not_a_vault(Lang::En), SMALLEST);
    walk_to(&mut desk, &Focus::Vault(VaultButton::Prepare));
    desk.keys(&[Named::Enter]);
    assert!(desk.app.vault_confirmation().is_some());
    assert_eq!(desk.app.focus, Some(Focus::Vault(VaultButton::Back)));
    assert!(desk.stop().is_some());
}
