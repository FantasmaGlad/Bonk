#![allow(clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use bonk_core::write::Phase;
use bonk_hal::{Bus, Lang};
use bonk_ops::job::{InsertedDisc, Tray};

use super::*;
use crate::catalog::{CatalogState, Choice, ChoiceSource, System};
use crate::event::{Event, Outcome, parse_line};
use crate::model::{Effect, Message, Nav};

const BURNER: &str = "usb-HL-DT-ST_DVDRAM_GP57";
const READER: &str = "ata-TSSTcorp_CDDVDROM";

fn drive(id: &str, records: &[&'static str]) -> DriveInfo {
    DriveInfo {
        id: id.to_owned(),
        path: "/dev/sr0".to_owned(),
        model: "DVDRAM GP57".to_owned(),
        bus: Bus::Usb,
        families: if records.is_empty() {
            Vec::new()
        } else {
            vec!["CD", "DVD"]
        },
        records: records.to_vec(),
        disc: Some(InsertedDisc {
            kind: Some("CD-RW"),
            state: Some("complete"),
            volume: None,
            size_bytes: None,
            catalog_image: None,
        }),
        capacity_bytes: Some(737_280_000),
        mount_points: vec!["/media/disc".to_owned()],
    }
}

fn listed() -> Model {
    let mut model = Model {
        lang: Lang::En,
        ..Model::default()
    };
    let drives = vec![drive(BURNER, &["CD-R", "CD-RW"]), drive(READER, &[])];
    let _ = model.update(Message::Burn(BurnMessage::Drives(Ok(drives))));
    model
}

fn chosen(image: &str, hash: &str) -> Model {
    let mut model = listed();
    let _ = model.update(Message::Select(BURNER.to_owned()));
    model.write = WriteState::Draft {
        disk_id: BURNER.to_owned(),
        image: image.to_owned(),
        hash: hash.to_owned(),
        raw: false,
        mbr: true,
        chosen: Instant::now()
            .checked_sub(Duration::from_secs(4))
            .expect("a clock past its first seconds"),
    };
    model
}

fn debian() -> System {
    System {
        id: String::new(),
        name: "Debian".to_owned(),
        uses: Vec::new(),
        base: None,
        icon: None,
        choices: vec![Choice {
            id: "debian-13-netinst-x86_64".to_owned(),
            name: "Debian".to_owned(),
            edition: None,
            label: "13".to_owned(),
            end_of_life: false,
            note: None,
            source: ChoiceSource::Download {
                url: "https://d/debian.iso".to_owned(),
                sha256: "ab".repeat(32),
                size_bytes: 700_000_000,
                file_name: None,
                hybrid: true,
            },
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
        }],
        not_affiliated_with: None,
    }
}

fn launched(model: &mut Model) -> Vec<String> {
    match model.update(Message::StartWrite).as_slice() {
        [Effect::StartWrite(args)] => args.clone(),
        other => panic!("no burn started: {other:?}"),
    }
}

#[test]
fn a_burner_is_listed_and_takes_a_draft_a_reader_does_not() {
    let mut model = listed();
    assert_eq!(model.drives().len(), 1);
    assert!(model.burns(BURNER) && !model.burns(READER));
    let _ = model.update(Message::Select(BURNER.to_owned()));
    assert_eq!(model.write.disk_id(), Some(BURNER));
    let _ = model.update(Message::Select(BURNER.to_owned()));
    model.show_all = true;
    assert_eq!(model.drives().len(), 2);
    let _ = model.update(Message::Select(READER.to_owned()));
    assert_eq!(model.selected.as_deref(), Some(READER));
    assert!(matches!(model.write, WriteState::Idle));
}

#[test]
fn a_drive_that_left_loses_the_selection_and_a_disk_refresh_keeps_it() {
    let mut model = listed();
    let _ = model.update(Message::Select(BURNER.to_owned()));
    let _ = model.update(Message::Loaded(Ok(Vec::new())));
    assert_eq!(model.write.disk_id(), Some(BURNER));
    let failed = BurnMessage::Drives(Err("udev unreadable".to_owned()));
    let _ = model.update(Message::Burn(failed));
    assert!(model.burn.drives.is_empty());
    assert_eq!(model.selected, None);
    assert!(matches!(model.write, WriteState::Idle));
}

#[test]
fn a_file_is_burned_with_its_hash_and_the_erase_option() {
    let hash = "cd".repeat(32);
    let mut model = chosen("/home/u/My images/x.iso", &hash);
    let _ = model.update(Message::Burn(BurnMessage::ToggleErase(true)));
    assert_eq!(
        model.equivalents(),
        [
            "bonk list".to_owned(),
            format!("bonk burn {BURNER} '/home/u/My images/x.iso' --sha256 {hash} --erase --yes"),
        ]
    );
    assert_eq!(model.logged_equivalents(), "bonk list");
    assert_eq!(
        launched(&mut model),
        [
            "burn",
            BURNER,
            "/home/u/My images/x.iso",
            "--sha256",
            hash.as_str(),
            "--erase",
            "--yes",
            "--progress",
            "json"
        ]
    );
    assert!(matches!(model.write, WriteState::Running { .. }));
}

#[test]
fn a_catalog_image_is_burned_by_its_identifier_through_the_route_in_use() {
    let mut model = chosen("https://d/debian.iso", &"ab".repeat(32));
    model.catalog = CatalogState::Ready(vec![debian()]);
    model.tor = Some("socks5h://127.0.0.1:9050".to_owned());
    model.use_tor = true;
    assert_eq!(model.burn_refusal("https://d/debian.iso", ""), None);
    assert_eq!(
        launched(&mut model),
        [
            "burn",
            BURNER,
            "--image",
            "debian-13-netinst-x86_64",
            "--yes",
            "--progress",
            "json",
            "--proxy",
            "socks5h://127.0.0.1:9050"
        ]
    );
}

fn raw_image() -> System {
    let mut system = debian();
    system.choices[0].id = "raspberry-pi-os-arm64".to_owned();
    system.choices[0].routes.disc = false;
    system
}

#[test]
fn an_image_for_another_support_is_burned_only_anyway_and_with_a_warning() {
    use crate::browse::BrowseMessage;
    const PI: &str = "raspberry-pi-os-arm64";
    let mut model = listed();
    model.catalog = CatalogState::Ready(vec![raw_image()]);
    let _ = model.update(Message::Select(BURNER.to_owned()));
    for message in [
        BrowseMessage::Open,
        BrowseMessage::OpenSystem("Debian".to_owned()),
        BrowseMessage::Whole(true),
        BrowseMessage::Write(PI.to_owned()),
    ] {
        let _ = model.update(Message::Browse(message));
    }
    assert_eq!(model.requested, None, "no plain write for a raw image");
    assert!(
        model
            .catalog_focus_order()
            .contains(&Focus::Anyway(PI.to_owned()))
    );
    let _ = model.update(Message::Browse(BrowseMessage::WriteAnyway(PI.to_owned())));
    assert_eq!(model.browse.anyway.as_deref(), Some(PI));
    let warning = model.anyway_warning().expect("a warning in the draft");
    assert!(
        warning.starts_with("Not a disc image: write it to a drive."),
        "{warning}"
    );
    assert!(warning.contains("may not start"), "{warning}");
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen = Instant::now()
            .checked_sub(Duration::from_secs(4))
            .expect("a clock past its first seconds");
    }
    let args = launched(&mut model);
    assert_eq!(args[2..5], ["--image", PI, "--anyway"], "{args:?}");
    let _ = model.update(Message::DismissWrite);
    assert_eq!(model.browse.anyway, None);
}

#[test]
fn an_address_outside_the_catalog_or_a_checksum_file_starts_nothing() {
    for (image, hash, refusal) in [
        ("https://e/x.iso", "", text::address_refusal(Lang::En)),
        ("/tmp/x.iso", "SHA256SUMS", text::hash_refusal(Lang::En)),
    ] {
        let mut model = chosen(image, hash);
        assert_eq!(model.burn_refusal(image, hash), Some(refusal));
        assert!(model.update(Message::StartWrite).is_empty());
        assert!(matches!(model.write, WriteState::Draft { .. }));
    }
    let mut offline = chosen("https://d/debian.iso", "");
    offline.offline = true;
    assert_eq!(
        offline.burn_refusal("https://d/debian.iso", ""),
        Some(offline.address_refusal())
    );
}

#[test]
fn each_draft_starts_without_the_erase_option() {
    let mut model = listed();
    let _ = model.update(Message::Select(BURNER.to_owned()));
    let _ = model.update(Message::Burn(BurnMessage::ToggleErase(true)));
    assert!(model.burn.erase);
    let _ = model.update(Message::Select(BURNER.to_owned()));
    let _ = model.update(Message::Select(BURNER.to_owned()));
    assert!(!model.burn.erase);
}

#[test]
fn the_keyboard_reaches_the_erase_box_and_no_disk_option() {
    let mut model = listed();
    model.advanced = true;
    let _ = model.update(Message::Select(BURNER.to_owned()));
    let order = model.focus_order();
    assert!(order.contains(&Focus::Erase) && order.contains(&Focus::Hash));
    assert!(!order.contains(&Focus::Raw) && !order.contains(&Focus::Mbr));
    model.focus = Some(Focus::Erase);
    let _ = model.update(Message::Nav(Nav::Activate));
    assert!(model.burn.erase);
}

#[test]
fn the_result_of_a_burn_is_not_read_as_a_vault_answer() {
    let line = r#"{"event":"result","dry_run":false,"disc":{"kind":"CD-RW","write_once":false,"erase":true,"free_bytes":736966656},"image_bytes":16000000,"burned":{"start_block":0,"blocks":8192},"verified":true,"tray":{"state":"reloaded"}}"#;
    let done = Burned {
        bytes: 16_000_000,
        verified: true,
        erased: true,
        tray: Tray::Reloaded,
    };
    assert_eq!(
        parse_line(line),
        Some(Event::Finished(Outcome::Burned(done.clone())))
    );
    assert_eq!(
        message(Lang::En, &done),
        "BURN FINISHED: 16.0 MB burned, read back and verified. The data the disc held was erased. The disc was ejected and loaded back: the system reads what was burned."
    );
    let kept = Burned {
        verified: false,
        erased: false,
        tray: Tray::Failed {
            error: "no answer".to_owned(),
        },
        ..done
    };
    assert_eq!(
        message(Lang::Fr, &kept),
        "GRAVURE TERMINÉE : 16,0 Mo gravés. Le disque n'a pas été rechargé : éjectez-le puis réinsérez-le pour que le système lise ce qui a été gravé."
    );
    let mut model = chosen("/tmp/x.iso", "");
    model.notify = true;
    let _ = launched(&mut model);
    let _ = model.update(Message::Write(Event::Finished(Outcome::Burned(kept))));
    assert!(model.notice().is_some());
}

#[test]
fn a_card_says_what_the_drive_records_and_what_it_holds() {
    let burner = drive(BURNER, &["CD-R", "CD-RW"]);
    assert_eq!(text::badge(Lang::En, &burner), "BURNER");
    assert_eq!(text::facts(Lang::En, &burner), "CD, DVD   USB");
    assert_eq!(
        text::disc_line(Lang::En, &burner),
        "Disc: CD-RW, holds data"
    );
    assert_eq!(
        text::details(Lang::Fr, &burner),
        [
            format!("/dev/sr0  {BURNER}"),
            "Grave : CD-R, CD-RW".to_owned(),
            "Monté sur /media/disc (démonté avant la gravure)".to_owned(),
        ]
    );
    let reader = DriveInfo {
        disc: None,
        ..drive(READER, &[])
    };
    assert_eq!(text::badge(Lang::Fr, &reader), "LECTURE SEULE");
    assert_eq!(text::facts(Lang::Fr, &reader), "USB");
    assert_eq!(
        text::disc_line(Lang::Fr, &reader),
        "Aucun disque dans le graveur"
    );
}

#[test]
fn an_erase_of_unknown_length_and_a_disc_awaited_show_no_byte_count() {
    assert_eq!(
        crate::text::progress(Lang::En, Phase::Erase, 0, None, 0.0),
        ("Erasing the disc...".to_owned(), 0.0)
    );
    assert_eq!(
        crate::text::progress(Lang::Fr, Phase::Insert, 0, None, 0.0),
        ("Insérez le disque vierge suivant...".to_owned(), 0.0)
    );
}
