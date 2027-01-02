// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

pub(super) fn shows(app: &App, text: &str) -> bool {
    Simulator::new(app.view()).find(text).is_ok()
}

#[test]
fn window_shows_the_key_and_not_the_system_disk() {
    let app = loaded(sample());
    assert!(shows(&app, "Test key"));
    assert!(shows(&app, "PROPOSÉ"));
    assert!(!shows(&app, "System disk"));
    assert!(!shows(&app, "Écrire"));
}

#[test]
fn settings_leave_the_main_page() {
    let mut app = loaded(sample());
    for absent in ["Actualiser", "English", "Disques internes non système"] {
        assert!(!shows(&app, absent), "{absent}");
    }
    assert!(shows(&app, "Paramètres"));
    let _ = app.update(Message::Settings(bonk_ui::settings::SettingsMessage::Open));
    for present in [
        "Langue",
        "Langue du système (Français)",
        "Thème",
        "Sombre",
        "Disques internes non système",
        "Bonk redémarre aussitôt pour l'appliquer.",
        "À propos",
        "Politique de confidentialité",
    ] {
        assert!(shows(&app, present), "{present}");
    }
    assert!(!shows(&app, "Test key"));
}

fn with_a_proxy() -> App {
    use bonk_ui::proxy::ProxyMessage;
    let mut app = loaded(sample());
    let _ = app.update(Message::Settings(bonk_ui::settings::SettingsMessage::Open));
    app.proxy.saved = bonk_net::ProxyAddress::parse("http://jean:hunter2@195.0.2.1:8080")
        .map_or(bonk_net::ProxySetting::None, bonk_net::ProxySetting::Saved);
    let _ = app.update(Message::Proxy(ProxyMessage::Address(
        "socks5://marie:s3cret@[2001:db8::1]:1080".to_owned(),
    )));
    app
}

#[test]
fn settings_show_the_proxy_relay_without_any_password() {
    let app = with_a_proxy();
    for present in [
        "Relais proxy",
        "En service : http://jean:***@195.0.2.1:8080",
        "socks5h://[2001:db8::1]:1080",
        "marie",
        "Tester",
        "Enregistrer",
        "Mettre en pause",
        "Retirer",
        "socks5:// devient socks5h:// : les noms sont résolus par le proxy, jamais sur cet appareil.",
    ] {
        assert!(shows(&app, present), "{present}");
    }
    assert!(!shows(&app, "hunter2"), "saved password on screen");
    assert!(!shows(&app, "s3cret"), "typed password on screen");
    let mut app = app;
    let _ = app.update(Message::Settings(bonk_ui::settings::SettingsMessage::Close));
    assert!(shows(&app, "Route : proxy http://195.0.2.1:8080"));
}

#[test]
fn a_paused_proxy_shows_the_direct_route_and_offers_to_resume() {
    let mut app = with_a_proxy();
    app.proxy.saved = bonk_net::ProxyAddress::parse("http://jean:hunter2@195.0.2.1:8080")
        .map_or(bonk_net::ProxySetting::None, bonk_net::ProxySetting::Paused);
    assert!(shows(&app, "Reprendre"));
    assert!(shows(
        &app,
        "En pause : http://jean:***@195.0.2.1:8080. Connexions directes jusqu'à la reprise."
    ));
    assert!(!shows(&app, "hunter2"));
    let _ = app.update(Message::Settings(bonk_ui::settings::SettingsMessage::Close));
    assert!(shows(&app, "Route : directe, proxy en pause"));
}

#[test]
fn window_explains_why_a_disk_is_left_out() {
    let mut app = loaded(sample());
    let _ = app.update(Message::ToggleAll(true));
    assert!(shows(&app, "INTERDIT"));
    assert!(shows(
        &app,
        "interdit : volume système (/dev/nvme0n1p2) ; /dev/nvme0n1p2 monté sur /"
    ));
}

#[test]
fn click_on_the_card_opens_the_detail() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = loaded(sample());
    let mut simulator = Simulator::new(app.view());
    simulator.click("Test key")?;
    let messages: Vec<Message> = simulator.into_messages().collect();
    assert!(
        matches!(messages.as_slice(), [Message::Select(id)] if id == "usb-key"),
        "{messages:?}"
    );
    for message in messages {
        let _ = app.update(message);
    }
    let serial = "Série : 4C530001   Nature : physique   Drapeau amovible du système : oui";
    assert!(shows(&app, "16,0 Go   KEY   USB"));
    assert!(!shows(&app, serial));
    let mut simulator = Simulator::new(app.view());
    simulator.click("Détails techniques")?;
    for message in simulator.into_messages() {
        let _ = app.update(message);
    }
    assert!(shows(&app, serial));
    assert!(shows(&app, "Masquer les détails techniques"));
    Ok(())
}

#[test]
fn failure_shows_in_plain_words() {
    let mut app = App::default();
    let _ = app.update(Message::Loaded(Err("udev database not found".to_owned())));
    assert!(shows(
        &app,
        "ERREUR : les disques n'ont pas pu être détectés."
    ));
    assert!(shows(&app, "Udev database not found"));
}

#[test]
fn optional_captures() -> Result<(), Box<dyn std::error::Error>> {
    let Some(dir) = std::env::var_os("BONK_GUI_CAPTURES") else {
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    captures_window(&dir)?;
    captures_writing(&dir)?;
    captures_vault(&dir)?;
    captures_incognito(&dir)?;
    captures_catalog(&dir)?;
    super::burn::captures(&dir)?;
    super::languages::captures(&dir)?;
    capture(&with_one_image(), 640.0, &dir, "window-library")
}

fn with_the_catalog() -> App {
    let mut app = loaded(sample());
    app.catalog = bonk_ui::catalog::CatalogState::Ready(super::menu::catalog_versions());
    let _ = app.update(Message::Browse(bonk_ui::browse::BrowseMessage::Open));
    app
}

fn captures_catalog(dir: &std::path::Path) -> Capture {
    use bonk_ui::browse::BrowseMessage;
    let mut app = with_the_catalog();
    capture(&app, 640.0, dir, "window-catalog")?;
    let _ = app.update(Message::Browse(BrowseMessage::OpenSystem(
        "Ubuntu".to_owned(),
    )));
    capture(&app, 640.0, dir, "window-catalog-system")?;
    let _ = app.update(Message::Browse(BrowseMessage::Download(first_variant(
        &app,
    ))));
    capture(&app, 640.0, dir, "window-catalog-download")
}

fn first_variant(app: &App) -> String {
    app.opened_system()
        .and_then(|system| system.choices.first())
        .map(|choice| choice.id.clone())
        .unwrap_or_default()
}

#[test]
fn catalog_tab_shows_systems_then_their_variants() {
    use bonk_ui::browse::BrowseMessage;
    let mut app = with_the_catalog();
    assert!(shows(&app, "Ubuntu"));
    let _ = app.update(Message::Browse(BrowseMessage::Search("zzz".to_owned())));
    assert!(shows(&app, "Aucun système ne correspond."));
    let _ = app.update(Message::Browse(BrowseMessage::Search(String::new())));
    let _ = app.update(Message::Browse(BrowseMessage::OpenSystem(
        "Ubuntu".to_owned(),
    )));
    assert!(shows(&app, "Écrire cette image"));
    assert!(shows(&app, "Tous les systèmes"));
    assert!(shows(&app, "Télécharger"));
}

#[test]
fn download_shows_on_the_system_page_then_its_result() {
    use bonk_ui::browse::BrowseMessage;
    use bonk_ui::event::Event;
    let mut app = with_the_catalog();
    let _ = app.update(Message::Browse(BrowseMessage::OpenSystem(
        "Ubuntu".to_owned(),
    )));
    let _ = app.update(Message::Browse(BrowseMessage::Download(first_variant(
        &app,
    ))));
    assert!(shows(&app, "Début du téléchargement..."));
    assert!(shows(&app, "Annuler"));
    let _ = app.update(Message::Browse(BrowseMessage::DownloadEvent(
        Event::Finished(Outcome::Downloaded {
            path: "/c/ubuntu.iso".to_owned(),
            bytes: 3_000_000_000,
        }),
    )));
    assert!(shows(
        &app,
        "Image téléchargée et contrôlée, gardée dans la bibliothèque (3,0 Go)."
    ));
}

fn captures_incognito(dir: &std::path::Path) -> Capture {
    let mut app = loaded(sample());
    capture(&app, 640.0, dir, "window-without-tor")?;
    let _ = app.update(Message::TorDetected(Some(
        "socks5h://127.0.0.1:9050".to_owned(),
    )));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    capture(&app, 640.0, dir, "window-tor-off")?;
    let _ = app.update(Message::ToggleTor(true));
    for palette in ["incognito_light", "incognito_dark"] {
        crate::theme::palette_tests::draw_with(palette, || {
            capture(&app, 640.0, dir, &format!("window-{palette}"))
        })?;
    }
    Ok(())
}

pub(super) type Capture = Result<(), Box<dyn std::error::Error>>;

pub(super) fn capture(app: &App, height: f32, dir: &std::path::Path, name: &str) -> Capture {
    capture_a(app, Size::new(960.0, height), dir, name)
}

pub(super) fn capture_a(app: &App, size: Size, dir: &std::path::Path, name: &str) -> Capture {
    Simulator::with_size(iced::Settings::default(), size, app.view())
        .snapshot(&crate::theme::bonk())?
        .matches_image(dir.join(name))?;
    Ok(())
}

fn captures_window(dir: &std::path::Path) -> Capture {
    let mut app = loaded(sample());
    let _ = app.update(Message::Select("usb-key".to_owned()));
    capture(&app, 640.0, dir, "window-key")?;
    let _ = app.update(Message::Settings(bonk_ui::settings::SettingsMessage::Open));
    capture(&app, 640.0, dir, "window-settings")?;
    capture(&with_a_proxy(), 1500.0, dir, "window-settings-proxy")?;
    crate::theme::palette_tests::draw_with("dark", || {
        capture(&app, 640.0, dir, "window-settings-dark")
    })?;
    app.focus = Some(Focus::Virtual);
    app.focus_shown = true;
    capture(&app, 640.0, dir, "window-focus-checkbox")?;
    let _ = app.update(Message::ToggleAll(true));
    let _ = app.update(Message::ToggleInternal(true));
    let _ = app.update(Message::Settings(bonk_ui::settings::SettingsMessage::Close));
    capture(&app, 640.0, dir, "window-all")?;
    let _ = app.update(Message::Select("usb-key".to_owned()));
    nav(&mut app, Nav::Escape);
    nav(&mut app, Nav::Previous);
    nav(&mut app, Nav::Previous);
    capture(&app, 640.0, dir, "window-focus")?;
    let mut error = App::default();
    let _ = error.update(Message::Loaded(Err("udev database not found".to_owned())));
    capture(&error, 640.0, dir, "window-error")
}

fn captures_writing(dir: &std::path::Path) -> Capture {
    let mut writing = loaded(sample());
    let _ = writing.update(Message::Select("usb-key".to_owned()));
    let _ = writing.update(Message::ImageInput(
        "/home/alice/images/debian-12.iso".to_owned(),
    ));
    capture_a(
        &writing,
        Size::new(640.0, 900.0),
        dir,
        "window-writing-narrow",
    )?;
    age_the_choice(&mut writing);
    writing.focus = Some(Focus::Action);
    writing.focus_shown = true;
    capture(&writing, 760.0, dir, "window-writing")?;
    writing.program = PathBuf::from("/does/not/exist");
    let _ = writing.update(Message::StartWrite);
    let _ = writing.update(Message::Write(transfer::Event::Progress {
        phase: Phase::Write,
        done: 1_300_000_000,
        total: Some(2_100_000_000),
        rate: 41e6,
        copy: None,
    }));
    capture(&writing, 760.0, dir, "window-progress")
}

fn captures_vault(dir: &std::path::Path) -> Capture {
    let mut vault_app = loaded(sample());
    let _ = vault_app.update(Message::Select("usb-key".to_owned()));
    let images = vec![
        (
            "debian-live-13.1.0-amd64-standard.iso".to_owned(),
            1_552_000_000,
        ),
        ("archlinux-x86_64.iso".to_owned(), 1_391_000_000),
    ];
    let disk_id = || "usb-key".to_owned();
    for (name, state) in [
        (
            "window-vault",
            VaultState::Ready {
                disk_id: disk_id(),
                images,
            },
        ),
        (
            "window-vault-missing",
            VaultState::NotVault { disk_id: disk_id() },
        ),
        (
            "window-vault-confirm",
            VaultState::Confirming {
                disk_id: disk_id(),
                action: bonk_ui::vault::VaultAction::Prepare,
                iso: None,
                asked: Instant::now() - Duration::from_secs(5),
            },
        ),
    ] {
        vault_app.vault = state;
        capture(&vault_app, 760.0, dir, name)?;
    }
    Ok(())
}

#[test]
fn vault_shows_under_its_disk() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Select("usb-key".to_owned()));
    app.vault = VaultState::Ready {
        disk_id: "usb-key".to_owned(),
        images: vec![("archlinux-x86_64.iso".to_owned(), 1_391_000_000)],
    };
    assert!(shows(&app, "archlinux-x86_64.iso"));
    app.vault = VaultState::Confirming {
        disk_id: "usb-key".to_owned(),
        action: bonk_ui::vault::VaultAction::Prepare,
        iso: None,
        asked: Instant::now() - Duration::from_secs(5),
    };
    assert!(shows(&app, "Effacer et préparer") || shows(&app, "Erase and prepare"));
    app.vault = VaultState::NotVault {
        disk_id: "usb-key".to_owned(),
    };
    let notice = |lang| bonk_ui::vault::VaultWords::new(lang).secure_boot;
    assert!(shows(&app, notice(Lang::Fr)) || shows(&app, notice(Lang::En)));
    app.vault = VaultState::NotVault {
        disk_id: "elsewhere".to_owned(),
    };
    assert!(!shows(&app, "Préparer en coffre") && !shows(&app, "Prepare as a vault"));
}
