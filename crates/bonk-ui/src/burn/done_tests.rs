// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used, clippy::panic)]

use bonk_core::write::{CopyNumber, Phase};
use bonk_hal::Lang;
use bonk_ops::job::{CopyCount, Tray};

use super::tests::{chosen, launched};
use super::*;
use crate::event::{Event, Outcome, parse_line};
use crate::model::Message;

const ONE: CopyCount = CopyCount {
    asked: 1,
    burned: 1,
};
const TEST_BURN: &str = r#"{"burned":{"blocks":3,"start_block":0},"copies":{"asked":1,"burned":1},"disc":{"erase":false,"free_bytes":736960512,"kind":"CD-R","write_once":true},"drive":{"bus":"usb","capacity_bytes":737280000,"disc":{"catalog_image":null,"kind":"CD-R","size_bytes":null,"state":"blank","volume":null},"families":["CD"],"id":"usb-Test_Burner_0001-0:0","model":"Test Burner","mount_points":[],"path":"/dev/sr9","records":["CD-R","CD-RW"]},"dry_run":false,"event":"result","image":{"bios":true,"declared_bytes":null,"el_torito":false,"kind":"bootable_disk","truncated":false,"udf":false,"uefi":false},"image_bytes":5000,"schema_version":1,"sha256":"e3105aca4d12ee621300086ecc873e328e51c404569ccb1b0d789477ac36dd03","sha256_checked":false,"sleep_blocked":true,"source":{"format":"raw","path":"/tmp/burn-test.img","size_bytes":5000},"speed":null,"test":true,"tray":null,"unmounted":[],"verified":false}"#;
const THREE_COPIES: &str = r#"{"burned":{"blocks":3,"start_block":0},"copies":{"asked":3,"burned":3},"disc":{"erase":false,"free_bytes":736960512,"kind":"CD-R","write_once":true},"drive":{"bus":"usb","capacity_bytes":737280000,"disc":{"catalog_image":null,"kind":"CD-R","size_bytes":null,"state":"blank","volume":null},"families":["CD"],"id":"usb-Test_Burner_0001-0:0","model":"Test Burner","mount_points":[],"path":"/dev/sr9","records":["CD-R","CD-RW"]},"dry_run":false,"event":"result","image":{"bios":true,"declared_bytes":null,"el_torito":false,"kind":"bootable_disk","truncated":false,"udf":false,"uefi":false},"image_bytes":5000,"schema_version":1,"sha256":"e3105aca4d12ee621300086ecc873e328e51c404569ccb1b0d789477ac36dd03","sha256_checked":false,"sleep_blocked":true,"source":{"format":"raw","path":"/tmp/burn-copies.img","size_bytes":5000},"speed":null,"test":false,"tray":{"state":"reloaded"},"unmounted":[],"verified":true}"#;

fn finished(line: &str) -> Burned {
    match parse_line(line) {
        Some(Event::Finished(Outcome::Burned(done))) => done,
        other => panic!("no burn result: {other:?}"),
    }
}

#[test]
fn a_test_burn_ends_as_a_success_that_wrote_nothing() {
    let done = finished(TEST_BURN);
    assert_eq!(
        done,
        Burned {
            bytes: 5000,
            verified: false,
            erased: false,
            test: true,
            copies: ONE,
            tray: None,
        }
    );
    assert_eq!(
        message(Lang::En, &done),
        "TEST BURN FINISHED: the drive ran the burn of 5.0 KB with the laser off. Nothing was written to the disc."
    );
    assert_eq!(
        message(Lang::Fr, &done),
        "GRAVURE D'ESSAI TERMINÉE : le graveur a fait la gravure de 5,0 Ko laser éteint. Rien n'a été écrit sur le disque."
    );
    let mut model = chosen("/tmp/x.iso", "");
    model.notify = true;
    let _ = launched(&mut model);
    let _ = model.update(Message::Write(Event::Finished(Outcome::Burned(done))));
    assert!(matches!(model.write, WriteState::Finished { .. }));
    assert!(model.notice().is_none());
}

#[test]
fn the_end_of_a_burn_counts_its_discs() {
    let done = finished(THREE_COPIES);
    assert_eq!(
        done.copies,
        CopyCount {
            asked: 3,
            burned: 3
        }
    );
    assert_eq!(
        message(Lang::En, &done),
        "BURN FINISHED: 3 discs of 5.0 KB burned, each read back and verified. The disc was ejected and loaded back: the system reads what was burned."
    );
    let stopped = Burned {
        verified: false,
        copies: CopyCount {
            asked: 3,
            burned: 2,
        },
        tray: None,
        ..done
    };
    assert_eq!(
        message(Lang::Fr, &stopped),
        "GRAVURE TERMINÉE : 2 sur 3 disques de 5,0 Ko gravés. Les autres copies n'ont pas été gravées."
    );
}

#[test]
fn each_disc_of_a_burn_in_copies_is_numbered_while_it_runs() {
    let line = r#"{"bytes_done":0,"bytes_per_second":0.0,"bytes_total":5000,"copy":{"number":1,"of":3},"elapsed_ms":0,"event":"progress","phase":"write","schema_version":1}"#;
    let copy = Some(CopyNumber { number: 1, of: 3 });
    assert!(matches!(parse_line(line), Some(Event::Progress { copy: c, .. }) if c == copy));
    let mut model = chosen("/tmp/x.iso", "");
    let _ = launched(&mut model);
    let _ = model.on_write_event(parse_line(line).expect("a progress line"));
    assert!(matches!(model.write, WriteState::Running { copy: c, .. } if c == copy));
    assert_eq!(
        text::copy_line(Lang::En, CopyNumber { number: 2, of: 3 }),
        "Disc 2 of 3"
    );
    assert_eq!(
        text::copy_line(Lang::Fr, CopyNumber { number: 2, of: 3 }),
        "Disque 2 sur 3"
    );
}

#[test]
fn the_result_of_a_burn_is_not_read_as_a_vault_answer() {
    let line = r#"{"event":"result","dry_run":false,"disc":{"kind":"CD-RW","write_once":false,"erase":true,"free_bytes":736966656},"image_bytes":16000000,"burned":{"start_block":0,"blocks":8192},"verified":true,"test":false,"copies":{"asked":1,"burned":1},"tray":{"state":"reloaded"}}"#;
    let done = Burned {
        bytes: 16_000_000,
        verified: true,
        erased: true,
        test: false,
        copies: ONE,
        tray: Some(Tray::Reloaded),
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
        tray: Some(Tray::Failed {
            error: "no answer".to_owned(),
        }),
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
