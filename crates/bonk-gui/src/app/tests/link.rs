// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::menu::{catalog_versions, shelf};
use super::panel::app_with_panel;
use super::rendering::shows;
use super::*;

const UBUNTU: &str = "ubuntu-26.04-desktop-x86_64";

fn draft(app: &App) -> Option<(&str, &str)> {
    match &app.write {
        WriteState::Draft { image, hash, .. } => Some((image.as_str(), hash.as_str())),
        _ => None,
    }
}

fn catalog_read(app: &mut App) {
    let _ = app.update(Message::CatalogLoaded(Ok(shelf())));
}

#[test]
fn requested_image_reads_the_catalog_without_waiting_for_a_disk() {
    let mut app = App::default();
    let effects = app.model.request_image(UBUNTU.to_owned());
    assert!(
        effects.contains(&Effect::LoadCatalog { proxy: None }),
        "{effects:?}"
    );
    assert!(shows(
        &app,
        "Lecture du catalogue pour trouver ubuntu-26.04-desktop-x86_64..."
    ));
    assert!(app.model.request_image(UBUNTU.to_owned()).is_empty());
}

#[test]
fn without_a_disk_the_image_waits_says_so_then_fills_the_draft() {
    let mut app = App::default();
    let _ = app.model.request_image(UBUNTU.to_owned());
    catalog_read(&mut app);
    assert!(matches!(app.write, WriteState::Idle));
    assert!(shows(
        &app,
        "Ubuntu 26.04.1 desktop LTS est choisi : sélectionnez le disque où l'écrire."
    ));
    let _ = app.update(Message::Loaded(Ok(sample())));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert_eq!(
        draft(&app),
        Some(("https://u/26.iso", "a".repeat(64).as_str()))
    );
    assert_eq!(app.chosen_image_line(), None);
    assert!(shows(&app, "Ubuntu 26.04.1 desktop LTS"));
}

#[test]
fn disk_is_not_asked_for_again_while_it_is_written_or_shows_its_result() {
    let mut app = app_with_panel();
    let _ = app.model.request_image(UBUNTU.to_owned());
    catalog_read(&mut app);
    let written = std::mem::take(&mut app.model.write);
    let disk_id = written.disk_id().unwrap_or_default().to_owned();
    assert!(shows(
        &app,
        "Ubuntu 26.04.1 desktop LTS est choisi : sélectionnez le disque où l'écrire."
    ));
    app.model.write = WriteState::Running {
        disk_id: disk_id.clone(),
        pid: None,
        phase: Phase::Write,
        done: 1,
        total: Some(2),
        rate: 1.0,
        copy: None,
    };
    assert_eq!(app.chosen_image_line(), None);
    app.model.write = WriteState::Finished {
        disk_id,
        outcome: Outcome::Failed {
            code: None,
            message: String::new(),
        },
    };
    assert_eq!(app.chosen_image_line(), None);
}

#[test]
fn already_chosen_disk_gets_the_image_when_the_catalog_is_read() {
    let mut app = app_with_panel();
    let _ = app.model.request_image(UBUNTU.to_owned());
    assert_eq!(draft(&app), Some(("", "")));
    catalog_read(&mut app);
    assert_eq!(
        draft(&app),
        Some(("https://u/26.iso", "a".repeat(64).as_str()))
    );
}

#[test]
fn requested_image_never_writes_by_itself() {
    let mut app = app_with_panel();
    let effects = app.model.request_image(UBUNTU.to_owned());
    assert!(!effects.iter().any(|e| matches!(e, Effect::StartWrite(_))));
    let effects = app.model.update(Message::CatalogLoaded(Ok(shelf())));
    assert!(effects.is_empty(), "{effects:?}");
    assert!(matches!(app.write, WriteState::Draft { .. }));
    let effects = app.model.update(Message::StartWrite);
    assert!(effects.is_empty(), "{effects:?}");
    assert!(matches!(app.write, WriteState::Draft { .. }));
}

#[test]
fn user_choice_wins_over_the_requested_image() {
    let mut app = app_with_panel();
    let _ = app.update(Message::ImageInput("/tmp/other.iso".to_owned()));
    let _ = app.model.request_image(UBUNTU.to_owned());
    catalog_read(&mut app);
    assert_eq!(draft(&app).map(|(image, _)| image), Some("/tmp/other.iso"));

    let mut app = app_with_panel();
    let _ = app.model.request_image(UBUNTU.to_owned());
    catalog_read(&mut app);
    let other = catalog_versions()[0].choices[1].clone();
    let _ = app.update(Message::MenuChose(Box::new(other)));
    assert_eq!(app.requested, None);
    let _ = app.update(Message::Select("usb-key".to_owned()));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert_eq!(draft(&app), Some(("", "")));
}

#[test]
fn requested_image_follows_a_disk_change() {
    let mut app = app_with_panel();
    let _ = app.model.request_image(UBUNTU.to_owned());
    catalog_read(&mut app);
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert!(matches!(app.write, WriteState::Idle));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert_eq!(
        draft(&app).map(|(image, _)| image),
        Some("https://u/26.iso")
    );
}

#[test]
fn unknown_or_unwritable_image_is_reported_and_fills_nothing() {
    let mut app = app_with_panel();
    let _ = app.model.request_image("missing-1".to_owned());
    catalog_read(&mut app);
    assert_eq!(draft(&app), Some(("", "")));
    assert!(shows(
        &app,
        "Le catalogue n'a pas d'image nommée missing-1."
    ));

    let mut app = app_with_panel();
    let _ = app.model.request_image("ubuntu-11".to_owned());
    catalog_read(&mut app);
    assert_eq!(draft(&app), Some(("", "")));
    assert!(shows(
        &app,
        "Ubuntu 11 ne peut pas être récupéré et écrit sur une clé par Bonk."
    ));
}

#[test]
fn unreadable_catalog_is_reported_for_the_requested_image() {
    let mut app = App::default();
    let _ = app.model.request_image(UBUNTU.to_owned());
    let _ = app.update(Message::CatalogLoaded(Err("offline".to_owned())));
    assert!(shows(
        &app,
        "Le catalogue n'a pas pu être lu : ubuntu-26.04-desktop-x86_64 n'est pas choisi."
    ));
}

#[test]
fn link_received_while_the_window_runs_picks_the_image() {
    let mut app = app_with_panel();
    catalog_read(&mut app);
    let _ = app.update(Message::RequestImage(UBUNTU.to_owned()));
    assert_eq!(app.requested.as_deref(), Some(UBUNTU));
    assert_eq!(
        draft(&app),
        Some(("https://u/26.iso", "a".repeat(64).as_str()))
    );
}
