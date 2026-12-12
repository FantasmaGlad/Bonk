use bonk_ops::job::{DriveInfo, InsertedDisc, Tray};
use bonk_ui::burn::Burned;

use super::*;

const BURNER: &str = "usb-HL-DT-ST_DVDRAM_GP57";

fn burner() -> DriveInfo {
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
        }),
        mount_points: Vec::new(),
    }
}

fn with_a_burner(disks: Vec<Disk>) -> App {
    let mut app = loaded(disks);
    app.program = Some(PathBuf::from("/does/not/exist"));
    let _ = app.update(Message::Burn(BurnMessage::Drives(Ok(vec![burner()]))));
    app
}

fn burner_chosen() -> App {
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
    }));
    assert!(shows(&app, "Effacement du disque...") && shows(&app, "Annuler"));
    let _ = app.update(Message::Write(transfer::Event::Finished(Outcome::Burned(
        Burned {
            bytes: 16_000_000,
            verified: true,
            erased: true,
            tray: Tray::Ejected,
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

pub(super) fn captures(dir: &std::path::Path) -> Capture {
    let mut app = burner_chosen();
    capture(&app, 640.0, dir, "window-burner")?;
    let _ = app.update(Message::ToggleAdvanced);
    let _ = app.update(Message::ImageInput("https://e.org/x.iso".to_owned()));
    let _ = app.update(Message::Burn(BurnMessage::ToggleErase(true)));
    let _ = app.update(Message::ToggleDetails);
    capture(&app, 800.0, dir, "window-burner-options")?;
    capture_a(&app, Size::new(560.0, 1100.0), dir, "window-burner-narrow")
}
