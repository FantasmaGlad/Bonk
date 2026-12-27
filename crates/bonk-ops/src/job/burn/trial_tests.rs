// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use bonk_optical::Status;
use bonk_optical::sim::Sim;

use super::bench::{Bench, CD_R, CD_R_BLOCKS, CD_RW, code, drive, image};
use super::*;

const DVD_PLUS_R: u16 = 0x1B;

fn test_job(bench: &Bench) -> BurnJob {
    BurnJob {
        test: true,
        ..bench.job()
    }
}

fn still_blank(bench: &Bench) -> bool {
    (bench.optical().open)(&drive(), Access::ReadOnly)
        .and_then(|mut burner| burner.disc_information())
        .is_ok_and(|disc| disc.status == Status::Empty)
}

#[test]
fn a_test_burn_runs_the_burn_and_neither_writes_nor_reads_back_the_disc() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "trial-cd-r", &image(5000));
    let done = bench.run(&test_job(&bench)).0.unwrap();
    assert!(done.test);
    assert_eq!(done.burned.map(|track| track.blocks), Some(3));
    assert!(!done.verified);
    assert!(done.tray.is_none());
    assert_eq!(
        *bench.opened.borrow(),
        [Access::ReadOnly, Access::ReadWrite]
    );
    assert!(still_blank(&bench));
    let burned = bench.run(&bench.job()).0.unwrap();
    assert!(!burned.test);
    assert!(burned.verified);
}

#[test]
fn a_test_burn_refuses_an_erasure_before_opening_the_drive() {
    let bench = Bench::new(Sim::blank(CD_RW, CD_R_BLOCKS), "trial-erase", &image(5000));
    let job = BurnJob {
        erase: true,
        ..test_job(&bench)
    };
    let (result, phases) = bench.run(&job);
    assert_eq!(code(result), Some(Code::InvalidArgument));
    assert!(phases.is_empty());
    assert!(bench.opened.borrow().is_empty());
}

#[test]
fn the_plan_of_a_test_burn_refuses_a_disc_without_a_test_mode() {
    let bench = Bench::new(
        Sim::blank(DVD_PLUS_R, CD_R_BLOCKS),
        "trial-dvd+r",
        &image(5000),
    );
    let job = BurnJob {
        dry_run: true,
        yes: false,
        ..test_job(&bench)
    };
    let refusal = bench.run(&job).0.err().unwrap();
    assert_eq!(refusal.code, Code::DiscRefused);
    assert_eq!(
        refusal.message,
        "a DVD+R disc cannot be burned in test mode: a test burn takes a blank CD-R, CD-RW or DVD-R"
    );
    let written = Bench::new(
        Sim::blank(CD_R, CD_R_BLOCKS).closed(),
        "trial-written",
        &image(5000),
    );
    let refusal = written.run(&test_job(&written)).0.err().unwrap();
    assert_eq!(
        refusal.message,
        "the disc is already written: insert a blank CD or DVD"
    );
}

#[test]
fn a_test_burn_asks_for_confirmation_without_the_write_once_warning() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "trial-yes", &image(5000));
    let job = BurnJob {
        yes: false,
        ..test_job(&bench)
    };
    let refusal = bench.run(&job).0.err().unwrap();
    assert_eq!(refusal.code, Code::ConfirmationRequired);
    assert_eq!(refusal.message, "burn without confirmation: add --yes");
}

#[test]
fn a_drive_that_drops_the_test_write_bit_burns_nothing() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS).dropping_test_write();
    let bench = Bench::new(sim, "trial-dropped", &image(5000));
    let refusal = bench.run(&test_job(&bench)).0.err().unwrap();
    assert_eq!(refusal.code, Code::DiscRefused);
    assert!(refusal.message.contains("cannot burn in test mode"));
    assert!(still_blank(&bench));
}

#[test]
fn the_checks_of_a_burn_keep_their_messages() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "trial-checks", &image(5000));
    let base = bench.job();
    for (job, message) in [
        (
            BurnJob {
                copies: 0,
                ..base.clone()
            },
            "a burn makes one copy or more",
        ),
        (
            BurnJob {
                copies: 2,
                ..test_job(&bench)
            },
            "a test burn writes nothing, so it makes no copies",
        ),
        (
            BurnJob {
                erase: true,
                ..test_job(&bench)
            },
            "a test burn writes nothing, so it erases nothing",
        ),
        (
            BurnJob {
                speed: Some(0),
                ..base.clone()
            },
            "a burn speed is a multiple of 1x, from 1",
        ),
    ] {
        let refusal = checked(&job).unwrap_err();
        assert_eq!(refusal.code, Code::InvalidArgument);
        assert_eq!(refusal.message, message);
        let typed = BurnRefusal::of(job.options(), job.copies, None).unwrap();
        assert_eq!(typed.to_string(), message);
    }
    assert_eq!(checked(&base).unwrap(), base.options());
}
