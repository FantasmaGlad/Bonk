use super::*;

fn choix(id: &str, label: &str, source: catalog::ChoiceSource) -> catalog::Choice {
    catalog::Choice {
        id: id.to_owned(),
        name: "Ubuntu".to_owned(),
        edition: None,
        label: label.to_owned(),
        end_of_life: false,
        note: None,
        source,
        desktop: None,
        media: "usb".to_owned(),
        arch: "x86_64".to_owned(),
        boot: None,
    }
}

pub(super) fn versions_du_catalogue() -> Vec<catalog::System> {
    let download = |url: &str, digit: &str| catalog::ChoiceSource::Download {
        url: url.to_owned(),
        sha256: digit.repeat(64),
        file_name: None,
        hybrid: false,
    };
    vec![catalog::System {
        id: String::new(),
        name: "Ubuntu".to_owned(),
        uses: vec!["office".to_owned(), "server".to_owned()],
        base: Some("ubuntu".to_owned()),
        icon: None,
        not_affiliated_with: None,
        choices: vec![
            choix(
                "ubuntu-26.04-desktop-x86_64",
                "26.04.1 desktop LTS",
                download("https://u/26.iso", "a"),
            ),
            choix(
                "ubuntu-24.04-desktop-x86_64",
                "24.04.5 desktop LTS",
                download("https://u/24.iso", "b"),
            ),
            choix(
                "ubuntu-11",
                "11",
                catalog::ChoiceSource::OfficialPage("https://p/".to_owned()),
            ),
        ],
    }]
}

pub(super) fn etagere() -> catalog::Shelf {
    catalog::Shelf {
        systems: versions_du_catalogue(),
        terms: bonk_ui::terms::Terms::default(),
        saved_copy: false,
    }
}

pub(super) fn app_avec_menu() -> App {
    let mut app = app_avec_panneau();
    let _ = app.update(Message::CatalogLoaded(Ok(etagere())));
    app
}

#[test]
fn menu_opens_names_the_versions_and_one_choice_sets_everything() {
    let mut app = app_avec_menu();
    assert!(contient(&app, "Choisir un système..."));
    assert!(!contient(&app, "Ubuntu 26.04.1 desktop LTS"));
    let _ = app.update(Message::ToggleMenu);
    assert!(contient(&app, "Ubuntu 26.04.1 desktop LTS"));
    assert!(contient(
        &app,
        "à télécharger sur https://p/, puis Autre image"
    ));

    if let WriteState::Draft { raw, mbr, .. } = &mut app.write {
        (*raw, *mbr) = (true, false);
    }
    let _ = app.update(Message::MenuChose(Box::new(
        versions_du_catalogue()[0].choices[0].clone(),
    )));
    assert!(matches!(
        &app.write,
        WriteState::Draft { image, hash, raw: false, mbr: true, .. }
            if image == "https://u/26.iso" && hash.len() == 64
    ));
    assert!(!app.menu_open);
    assert_eq!(
        app.focus,
        Some(Focus::Action),
        "le geste suivant est d'écrire"
    );
    assert!(
        contient(&app, "Ubuntu 26.04.1 desktop LTS"),
        "le choix reste nommé"
    );
    assert!(contient(
        &app,
        "Lien officiel et empreinte du catalogue signé : rien à régler."
    ));
}

#[test]
fn offline_the_catalog_disappears_and_a_web_url_is_refused() {
    let mut app = app_avec_menu();
    let _ = app.update(Message::Settings(
        bonk_ui::settings::SettingsMessage::Offline(true),
    ));
    let _ = app.update(Message::Settings(bonk_ui::settings::SettingsMessage::Close));
    assert!(!contient(&app, "Choisir un système..."));
    assert!(contient(
        &app,
        "Mode hors ligne : choisissez une image présente sur cet ordinateur."
    ));
    let _ = app.update(Message::ImageInput("https://u/26.iso".to_owned()));
    assert!(contient(
        &app,
        "Mode hors ligne : une adresse web n'est pas téléchargée."
    ));
}

#[test]
fn menu_filters_by_use_and_by_base() {
    let mut app = app_avec_menu();
    let _ = app.update(Message::ToggleMenu);
    let _ = app.update(Message::MenuBase(Some("debian".to_owned())));
    assert!(!contient(&app, "Ubuntu 26.04.1 desktop LTS"));
    let _ = app.update(Message::MenuBase(Some("ubuntu".to_owned())));
    let _ = app.update(Message::MenuCategory(Some("office".to_owned())));
    assert!(contient(&app, "Ubuntu 26.04.1 desktop LTS"));
    assert_eq!(
        app.menu_filter.base.as_deref(),
        Some("ubuntu"),
        "changer d'usage garde la base"
    );
}

#[test]
fn arrow_keys_walk_the_menu_and_enter_picks() {
    let mut app = app_avec_menu();
    app.focus = Some(Focus::Menu);
    let _ = app.update(Message::Nav(Nav::Activate));
    assert!(app.menu_open);
    let _ = app.update(Message::Nav(Nav::Down));
    let _ = app.update(Message::Nav(Nav::Down));
    assert_eq!(
        app.menu_index, 1,
        "la page officielle n'est pas une ligne à écrire"
    );
    let _ = app.update(Message::Nav(Nav::Activate));
    assert!(matches!(&app.write, WriteState::Draft { image, .. } if image == "https://u/24.iso"));

    let _ = app.update(Message::ToggleMenu);
    let _ = app.update(Message::Nav(Nav::Escape));
    assert!(!app.menu_open);
    assert!(app.selected.is_some(), "Échap referme le menu d'abord");
}

#[test]
fn catalog_unavailable_the_manual_path_shows() {
    let mut app = app_avec_panneau();
    assert!(!contient(&app, "Choisir l'image..."));
    let _ = app.update(Message::CatalogLoaded(Err("expired".to_owned())));
    assert!(contient(&app, "Liste des systèmes indisponible"));
    assert!(contient(&app, "Catalogue indisponible. Expired"));
    assert!(contient(&app, "Choisir l'image..."));
}

#[test]
fn options_fold_and_leave_the_keyboard_order() {
    let mut app = app_avec_menu();
    assert!(!app.focus_order().contains(&Focus::Hash));
    let _ = app.update(Message::ToggleAdvanced);
    assert!(app.focus_order().contains(&Focus::Hash));
    let _ = app.update(Message::ImagePicked(Some(PathBuf::from("/x.iso"))));
    assert!(app.advanced);
}

#[test]
fn single_offered_disk_is_selected_once() {
    let mut app = App {
        model: Model {
            auto_select: true,
            ..Model::default()
        },
        ..App::default()
    };
    let _ = app.update(Message::Loaded(Ok(sample())));
    assert_eq!(app.selected.as_deref(), Some("usb-cle"));
    assert!(matches!(app.write, WriteState::Draft { .. }));
    let _ = app.update(Message::Select("usb-cle".to_owned()));
    let _ = app.update(Message::Loaded(Ok(sample())));
    assert_eq!(app.selected, None);
    let mut deux = App {
        model: Model {
            auto_select: true,
            allow_virtual: false,
            show_internal: true,
            ..Model::default()
        },
        ..App::default()
    };
    let _ = deux.update(Message::Loaded(Ok(sample())));
    assert_eq!(deux.selected, None);
}

#[test]
fn tor_offered_only_when_present_never_checked_alone() {
    let mut app = app_avec_panneau();
    let _ = app.update(Message::ToggleTor(true));
    assert!(!app.use_tor, "sans Tor détecté, la case reste vide");
    let _ = app.update(Message::TorDetected(Some(
        "socks5h://127.0.0.1:9050".to_owned(),
    )));
    assert!(!app.use_tor, "détecté n'est pas activé");
    let _ = app.update(Message::ToggleTor(true));
    assert!(app.use_tor);
}

#[test]
fn language_is_chosen_in_settings_and_restarts() {
    use bonk_ui::settings::{LangChoice, SettingsMessage};
    let mut app = app_avec_panneau();
    assert!(app.status_line(1).contains("disque(s)"));
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    let _ = app.update(Message::Settings(SettingsMessage::Language(LangChoice::En)));
    assert_eq!(app.lang, bonk_hal::Lang::Fr);
    assert_eq!(app.lang_choice, LangChoice::En);
    assert_eq!(app.focus, Some(Focus::Language(LangChoice::En)));
}
