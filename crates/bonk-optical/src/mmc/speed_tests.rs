// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::tests::{drive, image};
use super::{BLOCK, BurnOptions, Burned, Mmc, OptionRefusal};
use crate::disc::Family;
use crate::error::OpticalError;
use crate::sim::Sim;

const SET_CD_SPEED: u8 = 0xBB;
const SET_STREAMING: u8 = 0xB6;
const MODE_SELECT: u8 = 0x55;
const WRITE: u8 = 0x2A;

fn at(multiple: u16) -> BurnOptions {
    BurnOptions {
        speed: Some(multiple),
        ..BurnOptions::default()
    }
}

fn burn_at(mmc: &mut Mmc<Sim>, options: BurnOptions) -> Result<Burned, OpticalError> {
    let data = image(2 * BLOCK);
    mmc.burn(&mut &data[..], data.len() as u64, options, &mut |_| {})
}

fn position(mmc: &Mmc<Sim>, opcode: u8) -> Option<usize> {
    mmc.scsi.log.iter().position(|logged| *logged == opcode)
}

#[test]
fn a_speed_is_a_multiple_of_the_single_speed_of_the_family_rounded_up() {
    assert_eq!(Family::Cd.kilobytes_per_second(1), 177);
    assert_eq!(Family::Cd.kilobytes_per_second(4), 706);
    assert_eq!(Family::Cd.kilobytes_per_second(48), 8468);
    assert_eq!(Family::Dvd.kilobytes_per_second(16), 22_160);
    assert_eq!(Family::DvdDualLayer.kilobytes_per_second(1), 1385);
    assert_eq!(Family::BluRay.kilobytes_per_second(6), 26_974);
}

#[test]
fn a_cd_is_burned_at_the_speed_set_by_set_cd_speed_before_its_write_parameters() {
    let mut mmc = drive(Sim::blank(0x09, 1000));
    assert!(burn_at(&mut mmc, at(4)).is_ok());
    assert_eq!(mmc.scsi.speeds, [(SET_CD_SPEED, 706)]);
    assert!(position(&mmc, SET_CD_SPEED) < position(&mmc, MODE_SELECT));
    assert_eq!(mmc.scsi.data, image(2 * BLOCK));
}

#[test]
fn a_dvd_streams_at_its_speed_and_falls_back_to_set_cd_speed() {
    let mut mmc = drive(Sim::blank(0x11, 1000));
    assert!(burn_at(&mut mmc, at(8)).is_ok());
    assert_eq!(mmc.scsi.speeds, [(SET_STREAMING, 11_080)]);
    let mut older = drive(Sim::blank(0x1B, 1000).refusing(SET_STREAMING));
    assert!(burn_at(&mut older, at(8)).is_ok());
    assert_eq!(older.scsi.speeds, [(SET_CD_SPEED, 11_080)]);
}

#[test]
fn a_speed_the_drive_refuses_stops_the_burn_before_any_write() {
    let mut mmc = drive(Sim::blank(0x09, 1000).refusing(SET_CD_SPEED));
    assert!(matches!(
        burn_at(&mut mmc, at(4)),
        Err(OpticalError::Command {
            command: "SET CD SPEED",
            ..
        })
    ));
    assert_eq!(position(&mmc, WRITE), None);
    assert!(!mmc.scsi.locked);
}

#[test]
fn without_a_speed_the_drive_keeps_its_own_and_a_null_speed_is_refused() {
    let mut mmc = drive(Sim::blank(0x09, 1000));
    assert!(burn_at(&mut mmc, BurnOptions::default()).is_ok());
    assert!(mmc.scsi.speeds.is_empty());
    let mut null = drive(Sim::blank(0x09, 1000));
    assert!(matches!(
        burn_at(&mut null, at(0)),
        Err(OpticalError::Options(OptionRefusal::NoSpeed))
    ));
    assert!(null.scsi.log.is_empty());
}
