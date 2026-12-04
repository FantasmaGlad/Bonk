use super::menu::{etagere, versions_du_catalogue};
use super::panel::app_avec_panneau;
use super::rendering::contient;
use super::*;

const UBUNTU: &str = "ubuntu-26.04-desktop-x86_64";

fn brouillon(app: &App) -> Option<(&str, &str)> {
    match &app.write {
        WriteState::Draft { image, hash, .. } => Some((image.as_str(), hash.as_str())),
        _ => None,
    }
}

fn catalogue_lu(app: &mut App) {
    let _ = app.update(Message::CatalogLoaded(Ok(etagere())));
}

#[test]
fn requested_image_reads_the_catalog_without_waiting_for_a_disk() {
    let mut app = App::default();
    let effects = app.model.request_image(UBUNTU.to_owned());
    assert!(
        effects.contains(&Effect::LoadCatalog { proxy: None }),
        "{effects:?}"
    );
    assert!(contient(
        &app,
        "Lecture du catalogue pour trouver ubuntu-26.04-desktop-x86_64..."
    ));
    assert!(app.model.request_image(UBUNTU.to_owned()).is_empty());
}

#[test]
fn without_a_disk_the_image_waits_says_so_then_fills_the_draft() {
    let mut app = App::default();
    let _ = app.model.request_image(UBUNTU.to_owned());
    catalogue_lu(&mut app);
    assert!(matches!(app.write, WriteState::Idle));
    assert!(contient(
        &app,
        "Ubuntu 26.04.1 desktop LTS est choisi : sélectionnez le disque où l'écrire."
    ));
    let _ = app.update(Message::Loaded(Ok(sample())));
    let _ = app.update(Message::Select("usb-cle".to_owned()));
    assert_eq!(
        brouillon(&app),
        Some(("https://u/26.iso", "a".repeat(64).as_str()))
    );
    assert!(!contient(&app, "sélectionnez le disque où l'écrire"));
    assert!(contient(&app, "Ubuntu 26.04.1 desktop LTS"));
}

#[test]
fn already_chosen_disk_gets_the_image_when_the_catalog_is_read() {
    let mut app = app_avec_panneau();
    let _ = app.model.request_image(UBUNTU.to_owned());
    assert_eq!(brouillon(&app), Some(("", "")));
    catalogue_lu(&mut app);
    assert_eq!(
        brouillon(&app),
        Some(("https://u/26.iso", "a".repeat(64).as_str()))
    );
}

#[test]
fn requested_image_never_writes_by_itself() {
    let mut app = app_avec_panneau();
    let effects = app.model.request_image(UBUNTU.to_owned());
    assert!(!effects.iter().any(|e| matches!(e, Effect::StartWrite(_))));
    let effects = app.model.update(Message::CatalogLoaded(Ok(etagere())));
    assert!(effects.is_empty(), "{effects:?}");
    assert!(matches!(app.write, WriteState::Draft { .. }));
    let effects = app.model.update(Message::StartWrite);
    assert!(effects.is_empty(), "{effects:?}");
    assert!(matches!(app.write, WriteState::Draft { .. }));
}

#[test]
fn user_choice_wins_over_the_requested_image() {
    let mut app = app_avec_panneau();
    let _ = app.update(Message::ImageInput("/tmp/autre.iso".to_owned()));
    let _ = app.model.request_image(UBUNTU.to_owned());
    catalogue_lu(&mut app);
    assert_eq!(
        brouillon(&app).map(|(image, _)| image),
        Some("/tmp/autre.iso")
    );

    let mut app = app_avec_panneau();
    let _ = app.model.request_image(UBUNTU.to_owned());
    catalogue_lu(&mut app);
    let autre = versions_du_catalogue()[0].choices[1].clone();
    let _ = app.update(Message::MenuChose(Box::new(autre)));
    assert_eq!(app.requested, None);
    let _ = app.update(Message::Select("usb-cle".to_owned()));
    let _ = app.update(Message::Select("usb-cle".to_owned()));
    assert_eq!(brouillon(&app), Some(("", "")));
}

#[test]
fn requested_image_follows_a_disk_change() {
    let mut app = app_avec_panneau();
    let _ = app.model.request_image(UBUNTU.to_owned());
    catalogue_lu(&mut app);
    let _ = app.update(Message::Select("usb-cle".to_owned()));
    assert!(matches!(app.write, WriteState::Idle));
    let _ = app.update(Message::Select("usb-cle".to_owned()));
    assert_eq!(
        brouillon(&app).map(|(image, _)| image),
        Some("https://u/26.iso")
    );
}

#[test]
fn unknown_or_unwritable_image_is_reported_and_fills_nothing() {
    let mut app = app_avec_panneau();
    let _ = app.model.request_image("absente-1".to_owned());
    catalogue_lu(&mut app);
    assert_eq!(brouillon(&app), Some(("", "")));
    assert!(contient(
        &app,
        "Le catalogue n'a pas d'image nommée absente-1."
    ));

    let mut app = app_avec_panneau();
    let _ = app.model.request_image("ubuntu-11".to_owned());
    catalogue_lu(&mut app);
    assert_eq!(brouillon(&app), Some(("", "")));
    assert!(contient(
        &app,
        "Ubuntu 11 ne peut pas être récupéré et écrit sur une clé par Bonk."
    ));
}

#[test]
fn unreadable_catalog_is_reported_for_the_requested_image() {
    let mut app = App::default();
    let _ = app.model.request_image(UBUNTU.to_owned());
    let _ = app.update(Message::CatalogLoaded(Err("hors ligne".to_owned())));
    assert!(contient(
        &app,
        "Le catalogue n'a pas pu être lu : ubuntu-26.04-desktop-x86_64 n'est pas choisi."
    ));
}

#[test]
fn link_received_while_the_window_runs_picks_the_image() {
    let mut app = app_avec_panneau();
    catalogue_lu(&mut app);
    let _ = app.update(Message::RequestImage(UBUNTU.to_owned()));
    assert_eq!(app.requested.as_deref(), Some(UBUNTU));
    assert_eq!(
        brouillon(&app),
        Some(("https://u/26.iso", "a".repeat(64).as_str()))
    );
}
