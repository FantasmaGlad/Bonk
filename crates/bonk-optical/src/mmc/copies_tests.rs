// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::tests::{drive, image};
use super::{BLOCK, BurnOptions, Mmc};
use crate::error::OpticalError;
use crate::sim::{Sim, TRAY};

const GET_CONFIGURATION: u8 = 0x46;

fn burn(mmc: &mut Mmc<Sim>, data: &[u8]) -> bool {
    mmc.burn(
        &mut &data[..],
        data.len() as u64,
        BurnOptions::default(),
        &mut |_| {},
    )
    .is_ok()
}

fn next(mmc: &mut Mmc<Sim>, waits: &mut Vec<String>, more: usize) -> Option<bool> {
    let mut waiting = |error: &OpticalError| {
        waits.push(error.to_string());
        waits.len() <= more
    };
    mmc.next_disc(BLOCK as u64, BurnOptions::default(), &mut waiting)
        .map(|fit| fit.is_some())
        .ok()
}

#[test]
fn the_next_disc_is_awaited_through_an_empty_tray_and_a_written_disc() {
    let sim = Sim::blank(0x09, 1000).inserting(&[false, true]);
    let mut mmc = drive(sim);
    let data = image(2 * BLOCK);
    assert!(burn(&mut mmc, &data));
    assert_eq!(mmc.eject().ok(), Some(true));
    assert!(mmc.scsi.is_open());
    let mut waits = Vec::new();
    assert_eq!(next(&mut mmc, &mut waits, 5), Some(true));
    assert_eq!(waits, ["the disc is already written"]);
    assert!(burn(&mut mmc, &data));
    assert_eq!(mmc.scsi.data, data);
}

#[test]
fn the_wait_for_the_next_disc_ends_when_it_is_given_up() {
    let mut mmc = drive(Sim::blank(0x09, 1000));
    assert_eq!(mmc.eject().ok(), Some(true));
    let mut waits = Vec::new();
    assert_eq!(next(&mut mmc, &mut waits, 2), Some(false));
    assert_eq!(waits.len(), 3);
    assert!(waits.iter().all(|wait| wait == "the drive holds no disc"));
}

#[test]
fn a_drive_failure_ends_the_wait_and_a_drive_without_eject_keeps_its_disc() {
    let mut failing = drive(Sim::blank(0x09, 1000).refusing(GET_CONFIGURATION));
    let mut waits = Vec::new();
    assert_eq!(next(&mut failing, &mut waits, 5), None);
    assert!(waits.is_empty());
    let mut kept = drive(Sim::blank(0x09, 1000).loading(TRAY, false));
    assert_eq!(kept.eject().ok(), Some(false));
    assert!(!kept.scsi.is_open());
}
