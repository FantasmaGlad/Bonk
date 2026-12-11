use std::time::Duration;

use super::{BLOCK, Burned, Fit, Mmc, Phase, Reload};
use crate::error::OpticalError;
use crate::scsi::Sense;
use crate::sim::{COMPLETE, POP_UP, Sim, TRAY};

const CD_R_BLOCKS: u32 = 359_844;

fn drive(sim: Sim) -> Mmc<Sim> {
    Mmc {
        scsi: sim,
        poll: Duration::ZERO,
    }
}

fn image(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8).collect()
}

fn burn(mmc: &mut Mmc<Sim>, image: &[u8]) -> (Result<Burned, OpticalError>, Vec<Phase>) {
    let mut phases = Vec::new();
    let result = mmc.burn(&mut &image[..], image.len() as u64, &mut |phase| {
        phases.push(phase)
    });
    (result, phases)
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
    let result = mmc.burn(&mut &data[..], 3 * BLOCK as u64, &mut progress);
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
    assert!(matches!(mmc.check(1), Err(OpticalError::NoDisc)));
}

#[test]
fn free_space_of_sequential_and_in_place_discs() {
    for (profile, capacity) in [(0x09, CD_R_BLOCKS), (0x12, 2_236_704)] {
        let fit = drive(Sim::blank(profile, capacity)).check(1).ok();
        assert_eq!(
            fit.map(|fit| fit.free_blocks),
            Some(capacity),
            "{profile:x}"
        );
    }
    let mut written = Sim::blank(0x12, 2_236_704);
    written.data = vec![0xEE; 20 * BLOCK];
    let fit = drive(written).check(1).ok();
    assert_eq!(fit.map(|fit| fit.free_blocks), Some(2_236_704));
}

#[test]
fn check_reads_the_disc_and_writes_nothing() {
    let mut mmc = drive(Sim::blank(0x09, CD_R_BLOCKS));
    assert_eq!(
        mmc.check(5000).ok(),
        Some(Fit {
            profile: 0x09,
            free_blocks: CD_R_BLOCKS
        })
    );
    for opcode in [0x1E, 0x2A, 0x53, 0x55, 0x5B] {
        assert_eq!(count(&mmc.scsi, opcode), 0, "{opcode:x}");
    }
    let mut written = drive(Sim::blank(0x09, CD_R_BLOCKS).closed());
    assert!(matches!(written.check(1), Err(OpticalError::NotBlank)));
    let mut small = drive(Sim::blank(0x09, 10));
    assert!(matches!(
        small.check(10 * BLOCK as u64 + 1),
        Err(OpticalError::TooSmall { .. })
    ));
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
