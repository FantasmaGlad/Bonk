// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Duration;

use super::{BLOCK, BurnOptions, Burned, Fit, Mmc, Phase, Reload};
use crate::error::OpticalError;
use crate::scsi::Sense;
use crate::sim::{COMPLETE, POP_UP, Sim, TRAY};

const CD_R_BLOCKS: u32 = 359_844;
const ERASE: BurnOptions = BurnOptions {
    erase: true,
    test: false,
    speed: None,
};

pub(super) fn drive(sim: Sim) -> Mmc<Sim> {
    Mmc {
        scsi: sim,
        poll: Duration::ZERO,
    }
}

pub(super) fn image(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8).collect()
}

fn burn(mmc: &mut Mmc<Sim>, image: &[u8]) -> (Result<Burned, OpticalError>, Vec<Phase>) {
    burn_with(mmc, image, false)
}

fn erase_then_burn(mmc: &mut Mmc<Sim>, image: &[u8]) -> (Result<Burned, OpticalError>, Vec<Phase>) {
    burn_with(mmc, image, true)
}

fn burn_with(
    mmc: &mut Mmc<Sim>,
    image: &[u8],
    erase: bool,
) -> (Result<Burned, OpticalError>, Vec<Phase>) {
    let mut phases = Vec::new();
    let result = mmc.burn(
        &mut &image[..],
        image.len() as u64,
        BurnOptions {
            erase,
            test: false,
            speed: None,
        },
        &mut |phase| phases.push(phase),
    );
    (result, phases)
}

fn holding_data(profile: u16, capacity: u32) -> Sim {
    let mut sim = Sim::blank(profile, capacity).closed();
    sim.data = vec![0xEE; 20 * BLOCK];
    sim
}

fn first(sim: &Sim, opcode: u8) -> Option<usize> {
    sim.log.iter().position(|op| *op == opcode)
}

fn count(sim: &Sim, opcode: u8) -> usize {
    sim.log.iter().filter(|op| **op == opcode).count()
}

#[test]
fn cd_r_is_burned_track_at_once_then_closed() {
    let mut mmc = drive(Sim::blank(0x09, CD_R_BLOCKS));
    let data = image(5000);
    let (result, phases) = burn(&mut mmc, &data);
    assert_eq!(
        result.ok(),
        Some(Burned {
            start: 0,
            blocks: 3
        })
    );
    let sim = &mmc.scsi;
    assert_eq!(&sim.data[..5000], &data[..]);
    assert_eq!(sim.data.len(), 3 * BLOCK);
    assert!(sim.data[5000..].iter().all(|byte| *byte == 0));
    assert_eq!(sim.page[..5], [0x05, 0x32, 0x41, 4, 8]);
    assert_eq!(sim.closes, [0b001, 0b010]);
    assert_eq!(sim.status, COMPLETE);
    assert!(!sim.locked);
    assert_eq!(
        phases,
        [
            Phase::Preparing,
            Phase::Writing {
                done: 5000,
                total: 5000
            },
            Phase::Closing { progress: None }
        ]
    );
}

#[test]
fn a_disc_refused_before_the_burn_is_not_announced_as_burning() {
    let mut mmc = drive(Sim::blank(0x09, CD_R_BLOCKS).closed());
    let (result, phases) = burn(&mut mmc, &image(BLOCK));
    assert!(matches!(result, Err(OpticalError::NotBlank)), "{result:?}");
    assert!(phases.is_empty(), "{phases:?}");
    assert!(mmc.scsi.data.is_empty());
}

#[test]
fn a_disc_touched_by_a_refused_reservation_is_announced_as_burning() {
    const RESERVE_TRACK: u8 = 0x53;
    let sim = Sim::blank(0x11, 2_298_496).refusing(RESERVE_TRACK);
    let (result, phases) = burn(&mut drive(sim), &image(BLOCK));
    assert!(result.is_err(), "{result:?}");
    assert_eq!(phases, [Phase::Preparing]);
}

#[test]
fn closing_reports_the_progress_the_drive_gives() {
    let sim = Sim::blank(0x09, CD_R_BLOCKS).closing_through(vec![Some(0x4000), None, Some(0xC000)]);
    let mut mmc = drive(sim);
    let (result, phases) = burn(&mut mmc, &image(BLOCK));
    assert!(result.is_ok());
    let closing: Vec<Option<u16>> = phases
        .iter()
        .filter_map(|phase| match phase {
            Phase::Closing { progress } => Some(*progress),
            _ => None,
        })
        .collect();
    assert_eq!(closing, [None, Some(0x4000), None, Some(0xC000)]);
    assert_eq!(mmc.scsi.closes, [0b001, 0b010]);
}

#[test]
fn a_tray_is_ejected_then_loaded_back() {
    let mut mmc = drive(Sim::blank(0x09, CD_R_BLOCKS));
    assert_eq!(mmc.reload().ok(), Some(Reload::Reloaded));
    assert_eq!(count(&mmc.scsi, 0x1B), 2);
    assert!(!mmc.scsi.is_open());
}

#[test]
fn a_tray_that_stays_out_is_reported_ejected() {
    for sim in [
        Sim::blank(0x09, CD_R_BLOCKS).loading(POP_UP, true),
        Sim::blank(0x09, CD_R_BLOCKS).refusing_load(),
    ] {
        let mut mmc = drive(sim);
        assert_eq!(mmc.reload().ok(), Some(Reload::Ejected));
        assert!(mmc.scsi.is_open());
    }
}

#[test]
fn a_drive_without_eject_keeps_its_disc() {
    let mut mmc = drive(Sim::blank(0x09, CD_R_BLOCKS).loading(TRAY, false));
    assert_eq!(mmc.reload().ok(), Some(Reload::Kept));
    assert_eq!(count(&mmc.scsi, 0x1B), 0);
}

#[test]
fn dvd_r_is_burned_disc_at_once_on_a_reserved_track() {
    let mut mmc = drive(Sim::blank(0x11, 2_298_496));
    let data = image(70 * BLOCK);
    let (result, _) = burn(&mut mmc, &data);
    assert_eq!(
        result.ok(),
        Some(Burned {
            start: 0,
            blocks: 70
        })
    );
    let sim = &mmc.scsi;
    assert_eq!(sim.data, data);
    assert_eq!(sim.reserved, Some(70));
    assert_eq!(sim.page[2..5], [0x42, 5, 8]);
    assert!(sim.closes.is_empty());
    assert_eq!(sim.status, COMPLETE);
    assert_eq!(count(sim, 0x2A), 3);
}

#[test]
fn dvd_plus_r_and_bd_r_are_finalized_without_write_parameters() {
    for (profile, finalize) in [(0x1B, 0b101), (0x2B, 0b101), (0x41, 0b110)] {
        let mut mmc = drive(Sim::blank(profile, 100_000));
        let (result, _) = burn(&mut mmc, &image(10 * BLOCK));
        assert!(result.is_ok(), "{profile:x}");
        assert_eq!(mmc.scsi.closes, [0b001, finalize], "{profile:x}");
        assert_eq!(count(&mmc.scsi, 0x55), 0, "{profile:x}");
        assert_eq!(mmc.scsi.status, COMPLETE, "{profile:x}");
    }
}

#[test]
fn new_dvd_plus_rw_is_formatted_then_its_formatting_ended() {
    let mut fresh = Sim::blank(0x1A, 2_295_104);
    fresh.background = 0;
    let mut mmc = drive(fresh);
    let (result, _) = burn(&mut mmc, &image(4 * BLOCK));
    assert!(result.is_ok());
    assert_eq!(count(&mmc.scsi, 0x04), 1);
    assert_eq!(mmc.scsi.closes, [0b010]);

    let mut mmc = drive(Sim::blank(0x1A, 2_295_104));
    let (result, _) = burn(&mut mmc, &image(4 * BLOCK));
    assert!(result.is_ok());
    assert_eq!(count(&mmc.scsi, 0x04), 0);
    assert!(mmc.scsi.closes.is_empty());
}

#[test]
fn in_place_discs_are_written_from_their_first_block() {
    for profile in [0x12, 0x43, 0x13] {
        let mut sim = Sim::blank(profile, 1000);
        sim.data = vec![0xEE; 20 * BLOCK];
        let mut mmc = drive(sim);
        let data = image(3 * BLOCK);
        let (result, _) = burn(&mut mmc, &data);
        assert_eq!(
            result.ok(),
            Some(Burned {
                start: 0,
                blocks: 3
            }),
            "{profile:x}"
        );
        assert_eq!(mmc.scsi.data[..3 * BLOCK], data[..], "{profile:x}");
    }
}

#[test]
fn written_discs_are_refused_before_the_tray_is_locked() {
    let mut mmc = drive(Sim::blank(0x09, CD_R_BLOCKS).written(COMPLETE));
    assert!(matches!(
        burn(&mut mmc, &image(BLOCK)).0,
        Err(OpticalError::NotBlank)
    ));
    let mut mmc = drive(Sim::blank(0x0A, CD_R_BLOCKS).written(COMPLETE));
    assert!(matches!(
        burn(&mut mmc, &image(BLOCK)).0,
        Err(OpticalError::NeedsErase)
    ));
    assert_eq!(count(&mmc.scsi, 0x1E), 0);
    assert_eq!(count(&mmc.scsi, 0x2A), 0);
}

#[test]
fn an_image_larger_than_the_disc_is_refused() {
    let mut mmc = drive(Sim::blank(0x09, 10));
    let result = burn(&mut mmc, &image(10 * BLOCK + 1)).0;
    assert!(matches!(
        result,
        Err(OpticalError::TooSmall { needed, available }) if needed == 10 * BLOCK as u64 + 1 && available == 10 * BLOCK as u64
    ));
    assert_eq!(count(&mmc.scsi, 0x2A), 0);
}

#[test]
fn a_full_drive_buffer_is_waited_out() {
    let mut sim = Sim::blank(0x09, CD_R_BLOCKS);
    sim.full_buffer = 3;
    let mut mmc = drive(sim);
    let data = image(40 * BLOCK);
    assert!(burn(&mut mmc, &data).0.is_ok());
    assert_eq!(mmc.scsi.data, data);
    assert_eq!(count(&mmc.scsi, 0x2A), 2 + 3);
}

#[test]
fn a_short_image_fails_and_unlocks_the_tray() {
    let mut mmc = drive(Sim::blank(0x09, CD_R_BLOCKS));
    let data = image(BLOCK);
    let mut progress = |_| {};
    let result = mmc.burn(
        &mut &data[..],
        3 * BLOCK as u64,
        BurnOptions::default(),
        &mut progress,
    );
    assert!(matches!(result, Err(OpticalError::Image(_))));
    assert!(!mmc.scsi.locked);
}

#[test]
fn pressed_and_unknown_discs_are_named() {
    let mut mmc = drive(Sim::blank(0x10, 1000));
    let error = burn(&mut mmc, &image(BLOCK)).0.err().map(|e| e.to_string());
    assert_eq!(error.as_deref(), Some("a DVD-ROM disc cannot be burned"));
    let mut mmc = drive(Sim::blank(0x50, 1000));
    let error = burn(&mut mmc, &image(BLOCK)).0.err().map(|e| e.to_string());
    assert_eq!(
        error.as_deref(),
        Some("this kind of disc (profile 0050h) cannot be burned")
    );
    let mut mmc = drive(Sim::blank(0, 0));
    assert!(matches!(
        mmc.check(1, BurnOptions::default()),
        Err(OpticalError::NoDisc)
    ));
}

#[test]
fn free_space_of_sequential_and_in_place_discs() {
    for (profile, capacity) in [(0x09, CD_R_BLOCKS), (0x12, 2_236_704)] {
        let fit = drive(Sim::blank(profile, capacity))
            .check(1, BurnOptions::default())
            .ok();
        assert_eq!(
            fit.map(|fit| fit.free_blocks),
            Some(capacity),
            "{profile:x}"
        );
    }
    let mut written = Sim::blank(0x12, 2_236_704);
    written.data = vec![0xEE; 20 * BLOCK];
    let fit = drive(written).check(1, BurnOptions::default()).ok();
    assert_eq!(fit.map(|fit| fit.free_blocks), Some(2_236_704));
}

#[test]
fn check_reads_the_disc_and_writes_nothing() {
    let mut mmc = drive(Sim::blank(0x09, CD_R_BLOCKS));
    assert_eq!(
        mmc.check(5000, BurnOptions::default()).ok(),
        Some(Fit {
            profile: 0x09,
            free_blocks: CD_R_BLOCKS,
            erases: false
        })
    );
    for opcode in [0x1E, 0x2A, 0x53, 0x55, 0x5B] {
        assert_eq!(count(&mmc.scsi, opcode), 0, "{opcode:x}");
    }
    let mut written = drive(Sim::blank(0x09, CD_R_BLOCKS).closed());
    assert!(matches!(
        written.check(1, BurnOptions::default()),
        Err(OpticalError::NotBlank)
    ));
    let mut small = drive(Sim::blank(0x09, 10));
    assert!(matches!(
        small.check(10 * BLOCK as u64 + 1, BurnOptions::default()),
        Err(OpticalError::TooSmall { .. })
    ));
}

#[test]
fn a_written_cd_rw_is_erased_under_lock_then_burned() {
    let sim = holding_data(0x0A, CD_R_BLOCKS).erasing_through(vec![Some(0x2000), Some(0xE000)]);
    let mut mmc = drive(sim);
    let data = image(5000);
    let (result, phases) = erase_then_burn(&mut mmc, &data);
    assert_eq!(
        result.ok(),
        Some(Burned {
            start: 0,
            blocks: 3
        })
    );
    let sim = &mmc.scsi;
    assert_eq!(sim.data.len(), 3 * BLOCK);
    assert_eq!(&sim.data[..5000], &data[..]);
    assert_eq!(count(sim, 0xA1), 1);
    assert!(first(sim, 0x1E) < first(sim, 0xA1));
    assert!(first(sim, 0xA1) < first(sim, 0x2A));
    assert_eq!(sim.status, COMPLETE);
    assert!(!sim.locked);
    assert_eq!(
        phases[..5],
        [
            Phase::Erasing { progress: None },
            Phase::Erasing {
                progress: Some(0x2000)
            },
            Phase::Erasing {
                progress: Some(0xE000)
            },
            Phase::Preparing,
            Phase::Writing {
                done: 5000,
                total: 5000
            },
        ]
    );
}

#[test]
fn a_written_dvd_rw_is_erased_then_burned_disc_at_once() {
    let mut mmc = drive(holding_data(0x14, 2_298_496));
    let data = image(40 * BLOCK);
    let (result, _) = erase_then_burn(&mut mmc, &data);
    assert!(result.is_ok());
    let sim = &mmc.scsi;
    assert_eq!(sim.data, data);
    assert_eq!(count(sim, 0xA1), 1);
    assert_eq!(sim.reserved, Some(40));
    assert_eq!(sim.page[2] & 0x0F, 2);
}

#[test]
fn erase_blanks_only_a_rewritable_disc_that_holds_data() {
    let mut blank = drive(Sim::blank(0x0A, CD_R_BLOCKS));
    assert!(erase_then_burn(&mut blank, &image(BLOCK)).0.is_ok());
    assert_eq!(count(&blank.scsi, 0xA1), 0);

    let mut in_place = Sim::blank(0x1A, 2_295_104);
    in_place.data = vec![0xEE; 20 * BLOCK];
    let mut in_place = drive(in_place);
    assert!(erase_then_burn(&mut in_place, &image(BLOCK)).0.is_ok());
    assert_eq!(count(&in_place.scsi, 0xA1), 0);

    let mut write_once = drive(Sim::blank(0x09, CD_R_BLOCKS).closed());
    assert!(matches!(
        erase_then_burn(&mut write_once, &image(BLOCK)).0,
        Err(OpticalError::NotBlank)
    ));
    assert_eq!(count(&write_once.scsi, 0xA1), 0);
}

#[test]
fn check_reads_the_room_an_erasure_frees_and_blanks_nothing() {
    for (profile, capacity) in [(0x0A, CD_R_BLOCKS), (0x14, 2_298_496)] {
        let mut mmc = drive(holding_data(profile, capacity));
        assert_eq!(
            mmc.check(5000, ERASE).ok(),
            Some(Fit {
                profile,
                free_blocks: capacity,
                erases: true
            }),
            "{profile:x}"
        );
        assert!(matches!(
            mmc.check(5000, BurnOptions::default()),
            Err(OpticalError::NeedsErase)
        ));
        assert_eq!(count(&mmc.scsi, 0xA1), 0, "{profile:x}");
        assert_eq!(mmc.scsi.data.len(), 20 * BLOCK, "{profile:x}");
    }
}

#[test]
fn an_image_larger_than_the_erased_disc_is_refused_before_the_erasure() {
    for profile in [0x0A, 0x14] {
        let mut mmc = drive(holding_data(profile, 10));
        let result = erase_then_burn(&mut mmc, &image(10 * BLOCK + 1)).0;
        assert!(
            matches!(result, Err(OpticalError::TooSmall { available, .. }) if available == 10 * BLOCK as u64),
            "{profile:x}"
        );
        assert_eq!(count(&mmc.scsi, 0xA1), 0, "{profile:x}");
        assert_eq!(count(&mmc.scsi, 0x1E), 0, "{profile:x}");
    }
}

#[test]
fn the_room_measured_after_the_erasure_decides() {
    let mut sim = holding_data(0x0A, 10);
    sim.atip_excess = 5;
    let mut mmc = drive(sim);
    let fit = mmc.check(12 * BLOCK as u64, ERASE).ok();
    assert_eq!(fit.map(|fit| fit.free_blocks), Some(15));
    let result = erase_then_burn(&mut mmc, &image(12 * BLOCK)).0;
    assert!(matches!(
        result,
        Err(OpticalError::TooSmall { available, .. }) if available == 10 * BLOCK as u64
    ));
    assert_eq!(count(&mmc.scsi, 0xA1), 1);
    assert_eq!(count(&mmc.scsi, 0x2A), 0);
    assert!(!mmc.scsi.locked);
}

#[test]
fn a_drive_that_names_no_room_or_refuses_to_blank_fails_the_burn() {
    let mut unformattable = holding_data(0x14, 1000);
    unformattable.profile = 0x11;
    let mut mmc = drive(unformattable);
    assert!(matches!(
        mmc.check(BLOCK as u64, ERASE),
        Err(OpticalError::Reply("READ FORMAT CAPACITIES"))
    ));

    let mut refusing = holding_data(0x0A, 1000);
    refusing.profile = 0x09;
    let mut mmc = drive(refusing);
    let result = erase_then_burn(&mut mmc, &image(BLOCK)).0;
    assert!(matches!(
        result,
        Err(OpticalError::Command {
            command: "BLANK",
            ..
        })
    ));
    assert_eq!(mmc.scsi.data.len(), 20 * BLOCK);
    assert!(!mmc.scsi.locked);
}

#[test]
fn burned_blocks_read_back() {
    let mut mmc = drive(Sim::blank(0x1B, 100_000));
    let data = image(5 * BLOCK);
    let burned = burn(&mut mmc, &data).0.ok();
    let mut back = vec![0u8; 5 * BLOCK];
    assert!(mmc.read(burned.map_or(0, |b| b.start), &mut back).is_ok());
    assert_eq!(back, data);
}

#[test]
fn sense_in_fixed_and_descriptor_formats() {
    let mut fixed = [0u8; 18];
    fixed[0] = 0xF0;
    fixed[2] = 0x02;
    fixed[12] = 0x04;
    fixed[13] = 0x08;
    let expected = Sense {
        key: 2,
        code: 4,
        qualifier: 8,
        progress: None,
    };
    assert_eq!(Sense::parse(&fixed), Some(expected));
    assert_eq!(Sense::parse(&[0x72, 0x02, 0x04, 0x08]), Some(expected));
    assert_eq!(Sense::parse(&fixed[..10]), None);
    assert_eq!(Sense::parse(&[]), None);
}

#[test]
fn progress_indication_in_fixed_and_descriptor_formats() {
    let mut fixed = [0u8; 18];
    fixed[0] = 0x70;
    fixed[2] = 0x02;
    fixed[12] = 0x04;
    fixed[13] = 0x07;
    fixed[15] = 0x80;
    fixed[16..18].copy_from_slice(&0x8000u16.to_be_bytes());
    assert_eq!(Sense::parse(&fixed).and_then(|s| s.progress), Some(0x8000));
    fixed[2] = 0x05;
    assert_eq!(Sense::parse(&fixed).and_then(|s| s.progress), None);
    fixed[2] = 0x02;
    fixed[15] = 0;
    assert_eq!(Sense::parse(&fixed).and_then(|s| s.progress), None);
    let descriptor = [
        0x72, 0x02, 0x04, 0x07, 0, 0, 0, 12, 0x05, 0x02, 0, 0, 0x02, 0x06, 0, 0, 0x80, 0x40, 0x00,
        0,
    ];
    assert_eq!(
        Sense::parse(&descriptor).and_then(|s| s.progress),
        Some(0x4000)
    );
    assert_eq!(
        Sense::parse(&descriptor[..12]).and_then(|s| s.progress),
        None
    );
}

struct Replying(Vec<u8>);

impl crate::scsi::Scsi for Replying {
    fn execute(
        &mut self,
        _cdb: &[u8],
        data: crate::scsi::Data<'_>,
        _timeout: Duration,
    ) -> Result<usize, crate::scsi::ScsiError> {
        let crate::scsi::Data::In(buf) = data else {
            return Ok(0);
        };
        let n = buf.len().min(self.0.len());
        buf[..n].copy_from_slice(&self.0[..n]);
        Ok(n)
    }
}

#[test]
fn the_recorded_extent_is_read_in_blocks_of_the_disc() {
    let mut mmc = drive(Sim::blank(0x09, CD_R_BLOCKS));
    assert!(burn(&mut mmc, &image(5000)).0.is_ok());
    assert_eq!(mmc.recorded_blocks().ok(), Some(5));
    assert_eq!(mmc.readable_blocks().ok(), Some(3));
    let mut dvd = drive(Sim::blank(0x11, 2_298_496));
    assert!(burn(&mut dvd, &image(5000)).0.is_ok());
    assert_eq!(dvd.recorded_blocks().ok(), Some(3));
    assert_eq!(dvd.readable_blocks().ok(), Some(3));
    let read = |reply: &[u8]| Mmc::new(Replying(reply.to_vec())).recorded_blocks();
    assert_eq!(read(&[0, 0, 0x01, 0, 0, 0, 0x08, 0]).ok(), Some(257));
    assert!(matches!(
        read(&[0, 0, 0x01, 0, 0, 0, 0x02, 0]),
        Err(OpticalError::Reply("READ CAPACITY"))
    ));
    assert!(matches!(
        read(&[0, 0, 0x01, 0]),
        Err(OpticalError::Reply("READ CAPACITY"))
    ));
}
