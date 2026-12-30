// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use bonk_core::write::{CopyNumber, Phase};
use bonk_hal::{Disk, EnumerateError};
use bonk_optical::BLOCK;
use bonk_optical::sim::{Sim, TRAY};

use super::bench::{Bench, CD_R, CD_R_BLOCKS, CD_RW, code, image};
use super::*;

type Seen = Vec<(Phase, Option<u16>)>;

fn copies(bench: &Bench, copies: u16) -> BurnJob {
    BurnJob {
        copies,
        ..bench.job()
    }
}

fn run(
    bench: &Bench,
    job: &BurnJob,
    stop: impl Fn(Phase, Option<CopyNumber>) -> bool,
) -> (Result<BurnDone, JobError>, Seen) {
    let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
    let io = bench.io();
    let deps = Deps {
        enumerate: &enumerate,
        io: &io,
    };
    let mut seen = Seen::new();
    let result = burn(job, &bench.optical(), &deps, &mut |p| {
        assert!(p.copy.is_none_or(|copy| copy.of == job.copies));
        let at = (p.phase, p.copy.map(|copy| copy.number));
        if seen.last() != Some(&at) {
            seen.push(at);
        }
        if stop(p.phase, p.copy) {
            Control::Cancel
        } else {
            Control::Continue
        }
    });
    (result, seen)
}

fn inserts(seen: &Seen) -> Vec<Option<u16>> {
    seen.iter()
        .filter(|(phase, _)| *phase == Phase::Insert)
        .map(|(_, copy)| *copy)
        .collect()
}

#[test]
fn each_copy_awaits_a_blank_disc_then_is_burned_and_read_back() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS).inserting(&[true, true]);
    let bench = Bench::new(sim, "copies-three", &image(3 * BLOCK));
    let (result, seen) = run(&bench, &copies(&bench, 3), |_, _| false);
    let done = result.unwrap();
    assert_eq!((done.copies.asked, done.copies.burned), (3, 3));
    assert!(done.verified);
    assert_eq!(done.tray, Some(Tray::Reloaded));
    assert_eq!(inserts(&seen), [Some(2), Some(3)]);
    assert_eq!(seen.last(), Some(&(Phase::Verify, Some(3))));
    let burning: Vec<_> = seen
        .iter()
        .filter(|(phase, _)| *phase != Phase::Source)
        .collect();
    assert!(burning.iter().all(|(_, copy)| copy.is_some()));
    assert!(!bench.sim.lock().unwrap().is_open());
}

#[test]
fn one_copy_carries_no_copy_number() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "copies-one", &image(BLOCK));
    let (result, seen) = run(&bench, &bench.job(), |_, _| false);
    let done = result.unwrap();
    assert_eq!((done.copies.asked, done.copies.burned), (1, 1));
    assert!(seen.iter().all(|(_, copy)| copy.is_none()));
    assert!(inserts(&seen).is_empty());
}

#[test]
fn a_stop_while_awaiting_a_disc_names_the_copies_burned() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "copies-stop", &image(BLOCK));
    let (result, seen) = run(&bench, &copies(&bench, 2), |phase, _| {
        phase == Phase::Insert
    });
    let refusal = result.err().unwrap();
    assert_eq!(refusal.code, Code::Cancelled);
    assert_eq!(
        refusal.message,
        "cancelled while waiting for a blank disc: 1 of 2 copies burned"
    );
    assert_eq!(inserts(&seen), [Some(2)]);
    assert!(bench.sim.lock().unwrap().is_open());
}

#[test]
fn a_failure_on_a_later_copy_names_that_copy() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS).inserting(&[true]);
    let bench = Bench::new(sim, "copies-later", &image(BLOCK));
    let (result, _) = run(&bench, &copies(&bench, 2), |phase, copy| {
        phase == Phase::Verify && copy.is_some_and(|copy| copy.number == 2)
    });
    let refusal = result.err().unwrap();
    assert_eq!(refusal.code, Code::Cancelled);
    assert!(
        refusal.message.starts_with("copy 2 of 2: "),
        "{}",
        refusal.message
    );
}

#[test]
fn a_cancel_before_a_later_copy_says_only_that_its_disc_is_untouched() {
    let cancelled_at = |call: usize| {
        let sim = Sim::blank(CD_R, CD_R_BLOCKS).inserting(&[true]);
        let bench = Bench::new(sim, "copies-cancel", &image(BLOCK));
        let asked = std::rc::Rc::new(std::cell::Cell::new(0));
        let calls = std::rc::Rc::clone(&asked);
        let io = crate::job::types::Io {
            cancelled: Box::new(move || {
                calls.set(calls.get() + 1);
                calls.get() == call
            }),
            ..bench.io()
        };
        let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
        let deps = Deps {
            enumerate: &enumerate,
            io: &io,
        };
        let mut before_the_second = None;
        let second = |p: &Progress| p.copy.is_some_and(|copy| copy.number == 2);
        let result = burn(&copies(&bench, 2), &bench.optical(), &deps, &mut |p| {
            if p.phase == Phase::Write && second(p) && before_the_second.is_none() {
                before_the_second = Some(asked.get());
            }
            Control::Continue
        });
        (result, before_the_second)
    };
    let (done, last_call) = cancelled_at(0);
    assert_eq!(done.unwrap().copies.burned, 2);
    let refusal = cancelled_at(last_call.unwrap()).0.err().unwrap();
    assert_eq!(refusal.code, Code::Cancelled);
    assert_eq!(
        refusal.message,
        "copy 2 of 2: cancelled before the burn: the disc was neither burned nor erased"
    );
}

#[test]
fn a_drive_without_eject_awaits_the_disc_swapped_by_hand() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS).loading(TRAY, false);
    let bench = Bench::new(sim, "copies-by-hand", &image(BLOCK));
    let (result, seen) = run(&bench, &copies(&bench, 2), |phase, _| {
        phase == Phase::Insert
    });
    assert_eq!(code(result), Some(Code::Cancelled));
    assert_eq!(inserts(&seen), [Some(2)]);
    assert!(!bench.sim.lock().unwrap().is_open());
}

#[test]
fn no_copy_and_test_copies_are_refused_before_opening_the_drive() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "copies-none", &image(BLOCK));
    let none = run(&bench, &copies(&bench, 0), |_, _| false).0;
    assert_eq!(
        none.err().map(|e| e.message),
        Some("a burn makes one copy or more".to_owned())
    );
    let tested = BurnJob {
        test: true,
        ..copies(&bench, 2)
    };
    assert_eq!(
        code(run(&bench, &tested, |_, _| false).0),
        Some(Code::InvalidArgument)
    );
    assert!(bench.opened.borrow().is_empty());
    let plan = BurnJob {
        dry_run: true,
        yes: false,
        ..copies(&bench, 4)
    };
    let planned = run(&bench, &plan, |_, _| false).0.unwrap();
    assert_eq!((planned.copies.asked, planned.copies.burned), (4, 0));
}

#[test]
fn a_later_rewritable_disc_holding_data_is_erased_when_the_burn_erases() {
    let sim = Sim::blank(CD_RW, CD_R_BLOCKS).inserting(&[false]);
    let bench = Bench::new(sim, "copies-erase", &image(BLOCK));
    let job = BurnJob {
        erase: true,
        ..copies(&bench, 2)
    };
    let inserts = std::cell::Cell::new(0);
    let (result, seen) = run(&bench, &job, |phase, _| {
        inserts.set(inserts.get() + u32::from(phase == Phase::Insert));
        inserts.get() > 1
    });
    let done = result.unwrap();
    assert!(!done.disc.erase);
    assert_eq!((done.copies.asked, done.copies.burned), (2, 2));
    assert!(seen.contains(&(Phase::Erase, Some(2))), "{seen:?}");
    assert!(!seen.contains(&(Phase::Erase, Some(1))), "{seen:?}");
}
