// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use std::cell::Cell;
use std::rc::Rc;

use bonk_core::write::Phase;
use bonk_hal::{Disk, EnumerateError};
use bonk_optical::BLOCK;
use bonk_optical::sim::Sim;

use super::bench::{Bench, CD_R, CD_R_BLOCKS, code, image};
use super::*;
use crate::job::types::Io;

fn stopped_at(bench: &Bench, job: &BurnJob, at: Phase) -> (JobError, Vec<Phase>) {
    let stopped = Rc::new(Cell::new(false));
    let asked = Rc::clone(&stopped);
    let io = Io {
        cancelled: Box::new(move || asked.get()),
        ..bench.io()
    };
    let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
    let deps = Deps {
        enumerate: &enumerate,
        io: &io,
    };
    let mut phases = Vec::new();
    let result = burn(job, &bench.optical(), &deps, &mut |p| {
        if phases.last() != Some(&p.phase) {
            phases.push(p.phase);
        }
        stopped.set(stopped.get() || p.phase == at);
        Control::Continue
    });
    (result.err().unwrap(), phases)
}

fn blank(name: &str, bytes: usize) -> Bench {
    Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), name, &image(bytes))
}

#[test]
fn a_stop_before_the_first_block_leaves_the_disc_blank() {
    let bench = blank("stop-before", 3 * BLOCK);
    let (error, phases) = stopped_at(&bench, &bench.job(), Phase::Source);
    assert_eq!(error.code, Code::Cancelled);
    assert_eq!(phases, [Phase::Source]);
    assert!(bench.run(&bench.job()).0.is_ok(), "still blank");
}

#[test]
fn a_stop_during_the_burn_waits_for_its_end_and_says_it_is_read_back_no_more() {
    for at in [Phase::Write, Phase::Close] {
        let bench = blank("stop-during", 3 * BLOCK);
        let (error, phases) = stopped_at(&bench, &bench.job(), at);
        assert_eq!(error.code, Code::Cancelled, "{at:?}");
        assert_eq!(
            phases,
            [Phase::Source, Phase::Write, Phase::Close, Phase::Verify],
            "{at:?}"
        );
        let again = bench.run(&bench.job()).0;
        assert_eq!(code(again), Some(Code::DiscRefused), "closed, {at:?}");
    }
}

#[test]
fn a_stop_during_a_copy_that_is_not_read_back_ends_at_the_next_disc() {
    let bench = blank("stop-copies", BLOCK);
    let job = BurnJob {
        verify: false,
        copies: 2,
        ..bench.job()
    };
    let (error, phases) = stopped_at(&bench, &job, Phase::Write);
    assert_eq!(
        error.message,
        "cancelled while waiting for a blank disc: 1 of 2 copies burned"
    );
    assert_eq!(phases.last(), Some(&Phase::Insert));
}

#[test]
fn a_stop_during_a_burn_whose_image_is_read_again_says_the_burn_ended() {
    let bench = blank("stop-again", BLOCK);
    let job = BurnJob {
        verify: false,
        expected_sha256: Some(super::changed_tests::sha256(&image(BLOCK))),
        ..bench.job()
    };
    let (error, phases) = stopped_at(&bench, &job, Phase::Close);
    assert_eq!(error.code, Code::Cancelled);
    assert_eq!(
        phases,
        [Phase::Source, Phase::Write, Phase::Close, Phase::Source]
    );
}
