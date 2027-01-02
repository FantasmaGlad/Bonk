// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn choice(id: &str, label: &str, source: catalog::ChoiceSource) -> catalog::Choice {
    catalog::Choice {
        id: id.to_owned(),
        name: "Ubuntu".to_owned(),
        version: "1".to_owned(),
        channel: bonk_catalog::manifest::Channel::Stable,
        edition: None,
        label: label.to_owned(),
        end_of_life: false,
        note: None,
        source,
        desktop: None,
        media: "usb".to_owned(),
        arch: "x86_64".to_owned(),
        boot: None,
        routes: bonk_catalog::search::Routes {
            drive: true,
            vault: true,
            disc: true,
            size_bytes: None,
        },
    }
}

pub(super) fn catalog_versions() -> Vec<catalog::System> {
    let download = |url: &str, digit: &str| catalog::ChoiceSource::Download {
        url: url.to_owned(),
        sha256: digit.repeat(64),
        size_bytes: 3_000_000_000,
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
            choice(
                "ubuntu-26.04-desktop-x86_64",
                "26.04.1 desktop LTS",
                download("https://u/26.iso", "a"),
            ),
            choice(
                "ubuntu-24.04-desktop-x86_64",
                "24.04.5 desktop LTS",
                download("https://u/24.iso", "b"),
            ),
            choice(
                "ubuntu-11",
                "11",
                catalog::ChoiceSource::OfficialPage("https://p/".to_owned()),
            ),
        ],
    }]
}

pub(super) fn shelf() -> catalog::Shelf {
    catalog::Shelf {
        systems: catalog_versions(),
        terms: bonk_ui::terms::Terms::default(),
        saved_copy: false,
    }
}

pub(super) fn app_with_menu() -> App {
    let mut app = app_with_panel();
    let _ = app.update(Message::CatalogLoaded(Ok(shelf())));
    app
}

#[test]
fn a_search_without_an_image_is_said() {
    let none = "Aucune image ne correspond à cette recherche et à ces filtres.";
    let mut app = app_with_menu();
    let _ = app.update(Message::ToggleMenu);
    assert!(!shows(&app, none));
    let _ = app.update(Message::MenuSearch("plan 9".to_owned()));
    assert!(shows(&app, none));
}

#[test]
fn menu_opens_names_the_versions_and_one_choice_sets_everything() {
    let mut app = app_with_menu();
    assert!(shows(&app, "Choisir un système..."));
    assert!(!shows(&app, "Ubuntu 26.04.1 desktop LTS"));
    let _ = app.update(Message::ToggleMenu);
    assert!(shows(&app, "Ubuntu 26.04.1 desktop LTS"));
    assert!(shows(
        &app,
        "à télécharger sur https://p/, puis Autre image"
    ));

    if let WriteState::Draft { raw, mbr, .. } = &mut app.write {
        (*raw, *mbr) = (true, false);
    }
    let _ = app.update(Message::MenuChose(Box::new(
        catalog_versions()[0].choices[0].clone(),
    )));
    assert!(matches!(
        &app.write,
        WriteState::Draft { image, hash, raw: false, mbr: true, .. }
            if image == "https://u/26.iso" && hash.len() == 64
    ));
    assert!(!app.menu_open);
    assert_eq!(app.focus, Some(Focus::Action), "the next step is to write");
    assert!(
        shows(&app, "Ubuntu 26.04.1 desktop LTS"),
        "the choice keeps its name"
    );
    assert!(shows(
        &app,
        "Lien officiel et empreinte du catalogue signé : rien à régler."
    ));
}

fn launched_write(app: &mut App) -> Vec<String> {
    age_the_choice(app);
    match app.start_write(false).as_slice() {
        [Effect::StartWrite(args)] => args.clone(),
        other => panic!("no write launched: {other:?}"),
    }
}

#[test]
fn in_incognito_a_write_goes_through_tor() {
    let tor = "socks5h://127.0.0.1:9050";
    let mut app = app_with_menu();
    let _ = app.update(Message::TorDetected(Some(tor.to_owned())));
    app.use_tor = true;
    while app.session.exits.leaving() != bonk_net::Leaving::Nothing {
        std::thread::yield_now();
    }
    let _ = app.update(Message::MenuChose(Box::new(
        catalog_versions()[0].choices[0].clone(),
    )));
    let args = launched_write(&mut app);
    assert!(
        args.windows(3)
            .any(|given| given == ["--proxy-is-tor", "--proxy", tor]),
        "{args:?}"
    );
}

#[test]
fn a_catalog_choice_is_written_by_its_id_to_stop_at_its_signed_size() {
    let mut app = app_with_menu();
    let _ = app.update(Message::MenuChose(Box::new(
        catalog_versions()[0].choices[0].clone(),
    )));
    let shown = app.equivalents().join("\n");
    assert!(
        shown.contains("bonk write usb-key --image ubuntu-26.04-desktop-x86_64 --yes"),
        "{shown}"
    );
    let args = launched_write(&mut app);
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--image", "ubuntu-26.04-desktop-x86_64"]),
        "{args:?}"
    );
    assert!(
        !args
            .iter()
            .any(|arg| arg.contains("u/26.iso") || arg.starts_with("--sha256")),
        "{args:?}"
    );
}

#[test]
fn a_catalog_choice_starts_the_countdown() {
    let mut app = app_with_menu();
    age_the_choice(&mut app);
    let _ = app.update(Message::MenuChose(Box::new(
        catalog_versions()[0].choices[0].clone(),
    )));
    assert!(app.start_write(false).is_empty());
}

#[test]
fn a_catalog_address_with_another_hash_keeps_the_hash_typed() {
    let mut app = app_with_menu();
    let _ = app.update(Message::MenuChose(Box::new(
        catalog_versions()[0].choices[0].clone(),
    )));
    let typed = "c".repeat(64);
    let _ = app.update(Message::HashInput(typed.clone()));
    let args = launched_write(&mut app);
    assert!(args.contains(&"https://u/26.iso".to_owned()), "{args:?}");
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--sha256", typed.as_str()]),
        "{args:?}"
    );
    assert!(!args.contains(&"--image".to_owned()), "{args:?}");
}

#[test]
fn offline_the_catalog_disappears_and_a_web_url_is_refused() {
    let mut app = app_with_menu();
    let _ = app.update(Message::Settings(
        bonk_ui::settings::SettingsMessage::Offline(true),
    ));
    let _ = app.update(Message::Settings(bonk_ui::settings::SettingsMessage::Close));
    assert!(!shows(&app, "Choisir un système..."));
    assert!(shows(
        &app,
        "Mode hors ligne : choisissez une image présente sur cet ordinateur."
    ));
    let _ = app.update(Message::ImageInput("https://u/26.iso".to_owned()));
    assert!(shows(
        &app,
        "Mode hors ligne : une adresse web n'est pas téléchargée."
    ));
}

#[test]
fn menu_filters_by_use_and_by_base() {
    let mut app = app_with_menu();
    let _ = app.update(Message::ToggleMenu);
    let _ = app.update(Message::MenuBase(Some("debian".to_owned())));
    assert!(!shows(&app, "Ubuntu 26.04.1 desktop LTS"));
    let _ = app.update(Message::MenuBase(Some("ubuntu".to_owned())));
    let _ = app.update(Message::MenuCategory(Some("office".to_owned())));
    assert!(shows(&app, "Ubuntu 26.04.1 desktop LTS"));
    assert_eq!(
        app.menu_filter.base.as_deref(),
        Some("ubuntu"),
        "changing the use keeps the base"
    );
}

#[test]
fn arrow_keys_walk_the_menu_and_enter_picks() {
    let mut app = app_with_menu();
    app.focus = Some(Focus::Menu);
    let _ = app.update(Message::Nav(Nav::Activate));
    assert!(app.menu_open);
    let _ = app.update(Message::Nav(Nav::Down));
    let _ = app.update(Message::Nav(Nav::Down));
    assert_eq!(
        app.menu_index, 1,
        "the official page is not a line to write"
    );
    let _ = app.update(Message::Nav(Nav::Activate));
    assert!(matches!(&app.write, WriteState::Draft { image, .. } if image == "https://u/24.iso"));

    let _ = app.update(Message::ToggleMenu);
    let _ = app.update(Message::Nav(Nav::Escape));
    assert!(!app.menu_open);
    assert!(app.selected.is_some(), "Escape closes the menu first");
}

#[test]
fn catalog_unavailable_the_manual_path_shows() {
    let mut app = app_with_panel();
    assert!(!shows(&app, "Choisir l'image..."));
    let _ = app.update(Message::CatalogLoaded(Err("expired".to_owned())));
    assert!(shows(&app, "Liste des systèmes indisponible"));
    assert!(shows(&app, "Catalogue indisponible. Expired"));
    assert!(shows(&app, "Choisir l'image..."));
}

#[test]
fn options_fold_and_leave_the_keyboard_order() {
    let mut app = app_with_menu();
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
    assert_eq!(app.selected.as_deref(), Some("usb-key"));
    assert!(matches!(app.write, WriteState::Draft { .. }));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    let _ = app.update(Message::Loaded(Ok(sample())));
    assert_eq!(app.selected, None);
    let mut two = App {
        model: Model {
            auto_select: true,
            allow_virtual: false,
            show_internal: true,
            ..Model::default()
        },
        ..App::default()
    };
    let _ = two.update(Message::Loaded(Ok(sample())));
    assert_eq!(two.selected, None);
}

#[test]
fn tor_offered_only_when_present_never_checked_alone() {
    let mut app = app_with_panel();
    let _ = app.update(Message::CatalogLoaded(Ok(shelf())));
    let _ = app.update(Message::ToggleTor(true));
    assert!(!app.use_tor, "without Tor detected, the box stays empty");
    let _ = app.update(Message::TorDetected(Some(
        "socks5h://127.0.0.1:9050".to_owned(),
    )));
    assert!(!app.use_tor, "detected is not enabled");
    let _ = app.update(Message::ToggleTor(true));
    assert!(app.use_tor);
}

#[test]
fn language_is_chosen_in_settings_and_restarts() {
    use bonk_ui::settings::{LangChoice, SettingsMessage};
    let mut app = app_with_panel();
    assert!(app.status_line(1).contains("disque(s)"));
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    let _ = app.update(Message::Settings(SettingsMessage::Language(LangChoice::En)));
    assert_eq!(app.lang, bonk_hal::Lang::Fr);
    assert_eq!(app.lang_choice, LangChoice::En);
    assert_eq!(app.focus, Some(Focus::LanguageMenu));
}
