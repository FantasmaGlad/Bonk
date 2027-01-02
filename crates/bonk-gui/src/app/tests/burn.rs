// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ops::job::{DriveInfo, InsertedDisc, Tray};
use bonk_ui::burn::Burned;

use super::*;

pub(super) const BURNER: &str = "usb-HL-DT-ST_DVDRAM_GP57";

pub(super) fn burner() -> DriveInfo {
    DriveInfo {
        id: BURNER.to_owned(),
        path: "/dev/sr0".to_owned(),
        model: "DVDRAM GP57".to_owned(),
        bus: Bus::Usb,
        families: vec!["CD", "DVD"],
        records: vec!["CD-R", "CD-RW", "DVD-R"],
        disc: Some(InsertedDisc {
            kind: Some("CD-RW"),
            state: Some("complete"),
            volume: None,
            size_bytes: None,
            catalog_image: None,
        }),
        capacity_bytes: Some(737_280_000),
        mount_points: Vec::new(),
    }
}

fn with_a_burner(disks: Vec<Disk>) -> App {
    let mut app = loaded(disks);
    app.program = PathBuf::from("/does/not/exist");
    let _ = app.update(Message::Burn(BurnMessage::Drives(Ok(vec![burner()]))));
    app
}

pub(super) fn burner_chosen() -> App {
    let mut app = with_a_burner(sample());
    let _ = app.update(Message::Select(BURNER.to_owned()));
    app
}

#[test]
fn a_burner_is_listed_after_the_disks_and_without_any_disk() {
    let alone = with_a_burner(Vec::new());
    for present in [
        "GRAVEURS",
        "DVDRAM GP57",
        "GRAVEUR",
        "CD, DVD   USB",
        "Disque : CD-RW, contient des données",
        "Choisissez un disque pour y écrire une image, ou un graveur pour la graver sur un disque.",
    ] {
        assert!(shows(&alone, present), "{present}");
    }
    let beside = with_a_burner(sample());
    assert!(shows(&beside, "Test key") && shows(&beside, "DVDRAM GP57"));
    assert!(!shows(&loaded(sample()), "GRAVEURS"));
}

#[test]
fn the_burn_panel_offers_the_erase_box_and_no_disk_option() {
    let mut app = burner_chosen();
    let _ = app.update(Message::ToggleAdvanced);
    for present in [
        "GRAVER UNE IMAGE SUR LE DISQUE DE CE GRAVEUR",
        "Effacer un disque réinscriptible qui contient des données, puis graver",
        "Graveur : DVDRAM GP57",
        "Graver ce disque (choisir une image)",
        "Un disque inscriptible une seule fois ne se grave qu'une fois : une gravure interrompue le rend inutilisable.",
        "Détails techniques",
    ] {
        assert!(shows(&app, present), "{present}");
    }
    for absent in [
        "ÉCRIRE UNE IMAGE SUR CE DISQUE",
        "Écrire et effacer ce disque (choisir une image)",
        "Écrire les octets tels quels, sans refuser une image non amorçable",
        bonk_ui::vault::VaultWords::new(bonk_hal::Lang::Fr).open,
    ] {
        assert!(!shows(&app, absent), "{absent}");
    }
    let _ = app.update(Message::Burn(BurnMessage::ToggleErase(true)));
    assert!(shows(
        &app,
        "Les données d'un disque réinscriptible seront effacées. Cette action est irréversible. Une gravure interrompue rend inutilisable un disque inscriptible une seule fois."
    ));
    let _ = app.update(Message::ToggleDetails);
    assert!(shows(&app, "Grave : CD-R, CD-RW, DVD-R"));
}

#[test]
fn the_advanced_section_offers_the_burn_options_and_says_what_they_drop() {
    let mut app = burner_chosen();
    let options = [
        "Gravure d'essai : le graveur fait toute la gravure laser éteint et n'écrit rien",
        "Vitesse, 4 pour 4x",
        "Copies : après chaque disque, le tiroir s'ouvre pour le disque vierge suivant",
        "Relire le disque et le comparer à l'image après la gravure",
    ];
    let unverified = "Le disque ne sera ni relu ni comparé à l'image : une gravure défectueuse passera inaperçue.";
    assert!(!options.iter().any(|option| shows(&app, option)));
    let _ = app.update(Message::ToggleAdvanced);
    for present in options {
        assert!(shows(&app, present), "{present}");
    }
    assert!(!shows(&app, unverified));
    let _ = app.update(Message::Burn(BurnMessage::ToggleVerify(false)));
    assert!(shows(&app, unverified));
    let _ = app.update(Message::Burn(BurnMessage::Speed("0".to_owned())));
    assert!(shows(
        &app,
        "Une vitesse de gravure est un multiple de 1x, à partir de 1."
    ));
    let _ = app.update(Message::ImageInput("/tmp/x.iso".to_owned()));
    age_the_choice(&mut app);
    let _ = app.update(Message::StartWrite);
    assert!(matches!(app.write, WriteState::Draft { .. }));
}

#[test]
fn an_option_set_in_the_closed_advanced_section_stays_in_the_warning() {
    let mut app = burner_chosen();
    let _ = app.update(Message::ToggleAdvanced);
    let _ = app.update(Message::Burn(BurnMessage::ToggleTest(true)));
    let _ = app.update(Message::ToggleAdvanced);
    assert!(!shows(
        &app,
        "Gravure d'essai : le graveur fait toute la gravure laser éteint et n'écrit rien"
    ));
    assert!(shows(
        &app,
        "Gravure d'essai : rien ne sera écrit sur le disque."
    ));
    let write_once = "Un disque inscriptible une seule fois ne se grave qu'une fois : une gravure interrompue le rend inutilisable.";
    assert!(!shows(&app, write_once));
    let two = "2 disques seront gravés l'un après l'autre : insérez un disque vierge à chaque ouverture du tiroir.";
    let _ = app.update(Message::Burn(BurnMessage::Copies("2".to_owned())));
    assert!(!shows(&app, two));
    assert!(shows(
        &app,
        "Une gravure d'essai n'écrit rien : elle ne fait aucune copie."
    ));
    let _ = app.update(Message::Burn(BurnMessage::ToggleTest(false)));
    assert!(shows(&app, write_once));
    assert!(!shows(
        &app,
        "Gravure d'essai : rien ne sera écrit sur le disque."
    ));
    assert!(shows(&app, two));
    let _ = app.update(Message::Burn(BurnMessage::Speed("8".to_owned())));
    assert!(shows(&app, "Vitesse demandée au graveur : 8x."));
}

#[test]
fn a_burn_waits_three_seconds_then_runs_and_shows_its_result() {
    let mut app = burner_chosen();
    let _ = app.update(Message::ImageInput("/tmp/x.iso".to_owned()));
    freeze_the_countdown(&mut app);
    let _ = app.update(Message::StartWrite);
    assert!(matches!(app.write, WriteState::Draft { .. }));
    age_the_choice(&mut app);
    assert!(shows(&app, "Graver ce disque"));
    let _ = app.update(Message::StartWrite);
    assert!(matches!(app.write, WriteState::Running { .. }));
    let _ = app.update(Message::Write(transfer::Event::Progress {
        phase: Phase::Erase,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    }));
    assert!(shows(&app, "Effacement du disque...") && shows(&app, "Annuler"));
    assert!(!shows(&app, "Disque 2 sur 3"));
    let _ = app.update(Message::Write(transfer::Event::Progress {
        phase: Phase::Write,
        done: 0,
        total: Some(16_000_000),
        rate: 0.0,
        copy: Some(bonk_core::write::CopyNumber { number: 2, of: 3 }),
    }));
    assert!(shows(&app, "Disque 2 sur 3"));
    let _ = app.update(Message::Write(transfer::Event::Finished(Outcome::Burned(
        Burned {
            bytes: 16_000_000,
            verified: true,
            erased: true,
            test: false,
            copies: bonk_ops::job::CopyCount {
                asked: 1,
                burned: 1,
            },
            tray: Some(Tray::Ejected),
        },
    ))));
    assert!(shows(
        &app,
        "GRAVURE TERMINÉE : 16,0 Mo gravés, relus et vérifiés. Les données que le disque contenait ont été effacées. Le tiroir est ouvert : repoussez le disque pour que le système lise ce qui a été gravé."
    ));
}

#[test]
fn an_address_outside_the_list_is_refused_on_screen() {
    let mut app = burner_chosen();
    let _ = app.update(Message::ImageInput("https://e.org/x.iso".to_owned()));
    age_the_choice(&mut app);
    assert!(shows(
        &app,
        "Un disque se grave depuis une image de la liste ou depuis un fichier de cet ordinateur."
    ));
    let _ = app.update(Message::StartWrite);
    assert!(matches!(app.write, WriteState::Draft { .. }));
}

const RAW: &str = "ubuntu-24.04-desktop-x86_64";

fn whole_list_on_a_burner() -> App {
    use bonk_ui::browse::BrowseMessage;
    let mut app = burner_chosen();
    let mut systems = super::menu::catalog_versions();
    systems[0].choices[1].routes.disc = false;
    app.catalog = bonk_ui::catalog::CatalogState::Ready(systems);
    for message in [
        BrowseMessage::Open,
        BrowseMessage::OpenSystem("Ubuntu".to_owned()),
    ] {
        let _ = app.update(Message::Browse(message));
    }
    assert!(!shows(&app, "Graver quand même"), "hidden for the burner");
    let _ = app.update(Message::Browse(BrowseMessage::Whole(true)));
    app
}

#[test]
fn an_image_for_a_drive_is_burned_anyway_behind_a_warning() {
    let mut app = whole_list_on_a_burner();
    for present in [
        "Pas une image de disque : écrivez-la sur une clé",
        "Graver quand même",
    ] {
        assert!(shows(&app, present), "{present}");
    }
    let _ = app.update(Message::Browse(
        bonk_ui::browse::BrowseMessage::WriteAnyway(RAW.to_owned()),
    ));
    assert!(shows(
        &app,
        "Pas une image de disque : écrivez-la sur une clé. Bonk grave ses octets comme un fichier : le disque risque de ne pas démarrer."
    ));
}

pub(super) fn captures(dir: &std::path::Path) -> Capture {
    let mut app = burner_chosen();
    capture(&app, 640.0, dir, "window-burner")?;
    let _ = app.update(Message::ToggleAdvanced);
    let _ = app.update(Message::ImageInput("https://e.org/x.iso".to_owned()));
    let _ = app.update(Message::Burn(BurnMessage::ToggleErase(true)));
    let _ = app.update(Message::Burn(BurnMessage::Speed("8".to_owned())));
    let _ = app.update(Message::Burn(BurnMessage::ToggleVerify(false)));
    let _ = app.update(Message::ToggleDetails);
    capture(&app, 800.0, dir, "window-burner-options")?;
    capture_a(&app, Size::new(560.0, 1100.0), dir, "window-burner-narrow")?;
    let mut app = whole_list_on_a_burner();
    capture(&app, 800.0, dir, "window-burner-whole-list")?;
    let _ = app.update(Message::Browse(
        bonk_ui::browse::BrowseMessage::WriteAnyway(RAW.to_owned()),
    ));
    capture(&app, 800.0, dir, "window-burner-anyway")
}
