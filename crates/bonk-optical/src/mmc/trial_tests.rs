// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::method::{CLOSE_SESSION, CLOSE_TRACK};
use super::tests::{drive, image};
use super::{BLOCK, BurnOptions, Burned, Mmc, OptionRefusal, Status};
use crate::error::OpticalError;
use crate::sim::Sim;

const TEST: BurnOptions = BurnOptions {
    erase: false,
    test: true,
    speed: None,
};
const MODE_SELECT: u8 = 0x55;
const WRITE: u8 = 0x2A;

fn test_burn(mmc: &mut Mmc<Sim>, image: &[u8]) -> Result<Burned, OpticalError> {
    mmc.burn(&mut &image[..], image.len() as u64, TEST, &mut |_| {})
}

fn blank_after(mmc: &mut Mmc<Sim>) -> bool {
    mmc.disc_information()
        .is_ok_and(|disc| disc.status == Status::Empty)
}

#[test]
fn a_test_burn_of_a_cd_r_runs_track_at_once_with_the_laser_off() {
    let mut mmc = drive(Sim::blank(0x09, 1000));
    let data = image(3 * BLOCK + 5);
    assert_eq!(
        test_burn(&mut mmc, &data).ok(),
        Some(Burned {
            start: 0,
            blocks: 4
        })
    );
    assert_eq!(mmc.scsi.page[2], 0x40 | 0x10 | 1);
    assert_eq!(mmc.scsi.simulated, 4);
    assert!(mmc.scsi.data.is_empty());
    assert_eq!(mmc.scsi.closes, [CLOSE_TRACK, CLOSE_SESSION]);
    assert!(!mmc.scsi.locked);
    assert!(blank_after(&mut mmc));
}

#[test]
fn a_test_burn_of_a_dvd_r_reserves_its_track_and_writes_nothing() {
    let mut mmc = drive(Sim::blank(0x11, 1000));
    let data = image(10 * BLOCK);
    assert_eq!(
        test_burn(&mut mmc, &data).ok(),
        Some(Burned {
            start: 0,
            blocks: 10
        })
    );
    assert_eq!(mmc.scsi.page[2], 0x40 | 0x10 | 2);
    assert_eq!(mmc.scsi.reserved, Some(10));
    assert!(mmc.scsi.data.is_empty());
    assert!(blank_after(&mut mmc));
}

#[test]
fn a_disc_burned_after_a_test_burn_is_written_with_the_laser_on() {
    let mut mmc = drive(Sim::blank(0x09, 1000));
    let data = image(2 * BLOCK);
    assert!(test_burn(&mut mmc, &data).is_ok());
    let burned = mmc.burn(
        &mut &data[..],
        data.len() as u64,
        BurnOptions::default(),
        &mut |_| {},
    );
    assert!(burned.is_ok());
    assert_eq!(mmc.scsi.page[2] & 0x10, 0);
    assert_eq!(mmc.scsi.data, data);
}

#[test]
fn a_test_burn_takes_only_a_cd_r_a_cd_rw_or_a_dvd_r() {
    for profile in [0x14, 0x15, 0x1B, 0x2B, 0x41, 0x1A, 0x13, 0x12, 0x43] {
        let mut mmc = drive(Sim::blank(profile, 1000));
        assert!(matches!(
            mmc.check(BLOCK as u64, TEST),
            Err(OpticalError::TestProfile(refused)) if refused == profile
        ));
        assert!(!mmc.scsi.log.contains(&MODE_SELECT));
    }
    for profile in [0x09, 0x0A, 0x11] {
        assert!(
            drive(Sim::blank(profile, 1000))
                .check(BLOCK as u64, TEST)
                .is_ok()
        );
    }
}

#[test]
fn a_test_burn_refuses_a_written_rewritable_disc_and_any_erasure() {
    let mut written = drive(Sim::blank(0x0A, 1000).closed());
    assert!(matches!(
        written.check(BLOCK as u64, TEST),
        Err(OpticalError::NotBlank)
    ));
    let mut blank = drive(Sim::blank(0x0A, 1000));
    let both = BurnOptions {
        erase: true,
        test: true,
        speed: None,
    };
    let data = image(BLOCK);
    assert!(matches!(
        blank.burn(&mut &data[..], BLOCK as u64, both, &mut |_| {}),
        Err(OpticalError::Options(OptionRefusal::TestErase))
    ));
    assert!(blank.scsi.log.is_empty());
}

#[test]
fn a_drive_that_drops_the_test_write_bit_writes_nothing() {
    let mut mmc = drive(Sim::blank(0x09, 1000).dropping_test_write());
    let data = image(BLOCK);
    assert!(matches!(
        test_burn(&mut mmc, &data),
        Err(OpticalError::TestIgnored)
    ));
    assert!(!mmc.scsi.log.contains(&WRITE));
    assert!(mmc.scsi.closes.is_empty());
    assert!(!mmc.scsi.locked);
}
