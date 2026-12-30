// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bonk_core::write::Phase;
use bonk_hal::{Disk, EnumerateError};
use bonk_optical::BLOCK;
use bonk_optical::sim::Sim;
use bonk_optical::{Data, Mmc, Scsi, ScsiError};

use super::bench::{Bench, CD_R, CD_R_BLOCKS, CD_RW, DRIVE_ID, Shared, code, drive, image};
use super::*;
use crate::job::types::Io;

type Opened = Rc<RefCell<Vec<(String, Access)>>>;

fn listing(bench: &Bench, lists: Vec<Vec<Drive>>) -> (Optical, Opened) {
    let opened = Opened::default();
    let (seen, open) = (Rc::clone(&opened), bench.optical().open);
    let asked = Cell::new(0);
    let optical = Optical {
        drives: Box::new(move || {
            let at = asked.replace(asked.get() + 1);
            Ok(lists[at.min(lists.len() - 1)].clone())
        }),
        open: Box::new(move |drive, access| {
            seen.borrow_mut().push((drive.path.clone(), access));
            open(drive, access)
        }),
    };
    (optical, opened)
}

fn burned_with(optical: &Optical, bench: &Bench) -> Option<JobError> {
    let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
    let deps = Deps {
        enumerate: &enumerate,
        io: &bench.io(),
    };
    burn(&bench.job(), optical, &deps, &mut |_| Control::Continue).err()
}

fn blank(name: &str) -> Bench {
    Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), name, &image(BLOCK))
}

fn placed(path: &str, serial: Option<&str>, location: Option<&str>) -> Drive {
    Drive {
        path: path.to_owned(),
        serial: serial.map(str::to_owned),
        location: location.map(str::to_owned),
        ..drive()
    }
}

#[test]
fn another_burner_under_the_chosen_identifier_is_not_opened_for_writing() {
    for (now, refusal) in [
        (
            vec![placed("/dev/sr9", Some("0002"), None)],
            Code::IdentityChanged,
        ),
        (Vec::new(), Code::DiskNotFound),
    ] {
        let bench = blank("guard-replaced");
        let chosen = placed("/dev/sr9", Some("0001"), None);
        let (optical, opened) = listing(&bench, vec![vec![chosen], now]);
        let error = burned_with(&optical, &bench).unwrap();
        assert_eq!(error.code, refusal, "{}", error.message);
        assert!(error.message.contains(DRIVE_ID), "{}", error.message);
        assert_eq!(
            *opened.borrow(),
            [("/dev/sr9".to_owned(), Access::ReadOnly)]
        );
    }
}

#[test]
fn a_burner_without_a_serial_is_told_by_its_port() {
    let bench = blank("guard-port");
    let at = |port| vec![placed("/dev/sr9", None, Some(port))];
    let (optical, opened) = listing(&bench, vec![at("left"), at("right")]);
    let error = burned_with(&optical, &bench).unwrap();
    assert_eq!(error.code, Code::IdentityChanged);
    assert_eq!(opened.borrow().len(), 1);
}

#[test]
fn a_burner_renamed_meanwhile_is_opened_under_its_new_name() {
    let bench = blank("guard-renamed");
    let at = |path| vec![placed(path, Some("0001"), None)];
    let (optical, opened) = listing(&bench, vec![at("/dev/sr0"), at("/dev/sr1")]);
    assert!(burned_with(&optical, &bench).is_none());
    assert_eq!(
        *opened.borrow(),
        [
            ("/dev/sr0".to_owned(), Access::ReadOnly),
            ("/dev/sr1".to_owned(), Access::ReadWrite)
        ]
    );
}

#[test]
fn twin_burners_are_burned_only_when_each_has_a_port_of_its_own() {
    let pair = |left, right| {
        let second = Drive {
            id: "usb-Test_Burner_0001-0:0-2".to_owned(),
            ..placed("/dev/sr1", Some("0001"), right)
        };
        vec![vec![placed("/dev/sr0", Some("0001"), left), second]]
    };
    let bench = blank("guard-twins");
    for (left, right) in [(None, None), (Some("same"), Some("same"))] {
        let (optical, opened) = listing(&bench, pair(left, right));
        let error = burned_with(&optical, &bench).unwrap();
        assert_eq!(error.code, Code::TargetRefused, "{}", error.message);
        assert!(error.message.contains("unplug"), "{}", error.message);
        assert!(opened.borrow().is_empty());
    }
    let (optical, opened) = listing(&bench, pair(Some("left"), Some("right")));
    assert!(burned_with(&optical, &bench).is_none());
    assert!(opened.borrow().iter().all(|(path, _)| path == "/dev/sr0"));
}

fn cancelled_once_opened(bench: &Bench, times: usize) -> Io {
    let opened = Rc::clone(&bench.opened);
    Io {
        cancelled: Box::new(move || opened.borrow().len() >= times),
        ..bench.io()
    }
}

#[test]
fn a_cancel_before_the_burn_leaves_the_disc_as_it_was() {
    let sim = Sim::blank(CD_RW, CD_R_BLOCKS).closed();
    let bench = Bench::new(sim, "guard-cancel", &image(BLOCK)).mounted(&["/media/u/DISC"]);
    let erasing = BurnJob {
        erase: true,
        ..bench.job()
    };
    for opened in 1..=2 {
        bench.opened.borrow_mut().clear();
        let unmounted = Rc::new(Cell::new(false));
        let seen = Rc::clone(&unmounted);
        let io = Io {
            unmount: Box::new(move |disk, _| {
                seen.set(true);
                Ok(bonk_hal::mount_points(disk))
            }),
            ..cancelled_once_opened(&bench, opened)
        };
        let (result, phases) = bench.run_with(&erasing, &io);
        let error = result.err().unwrap();
        assert_eq!(error.code, Code::Cancelled, "{}", error.message);
        assert!(
            error.message.contains("neither burned nor erased"),
            "{}",
            error.message
        );
        assert_eq!(unmounted.get(), opened == 2);
        assert!(!phases.contains(&Phase::Close), "{phases:?}");
        assert_eq!(bench.opened.borrow().len(), opened);
    }
    assert_eq!(code(bench.run(&bench.job()).0), Some(Code::DiscRefused));
}

#[test]
fn a_burner_exchanged_during_the_unmount_is_not_opened_for_writing() {
    let bench = blank("guard-unmount");
    let mounted = |serial| Drive {
        mount_points: vec!["/media/u/DISC".to_owned()],
        ..placed("/dev/sr9", Some(serial), None)
    };
    let chosen = vec![mounted("0001")];
    let other = vec![placed("/dev/sr9", Some("0002"), None)];
    let (optical, opened) = listing(&bench, vec![chosen.clone(), chosen, other]);
    let io = Io {
        unmount: Box::new(|disk, _| Ok(bonk_hal::mount_points(disk))),
        ..bench.io()
    };
    let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
    let deps = Deps {
        enumerate: &enumerate,
        io: &io,
    };
    let result = burn(&bench.job(), &optical, &deps, &mut |_| Control::Continue);
    assert_eq!(code(result), Some(Code::IdentityChanged));
    let only_checked = [("/dev/sr9".to_owned(), Access::ReadOnly)];
    assert_eq!(*opened.borrow(), only_checked);
}

struct Counted {
    disc: Shared,
    commands: Arc<AtomicUsize>,
}

impl Scsi for Counted {
    fn execute(
        &mut self,
        cdb: &[u8],
        data: Data<'_>,
        timeout: Duration,
    ) -> Result<usize, ScsiError> {
        self.commands.fetch_add(1, Ordering::SeqCst);
        self.disc.execute(cdb, data, timeout)
    }
}

#[test]
fn a_cancel_while_the_disc_is_checked_again_burns_nothing() {
    let bench = blank("guard-check");
    let commands = Arc::new(AtomicUsize::new(0));
    let (sim, seen) = (Arc::clone(&bench.sim), Arc::clone(&commands));
    let optical = Optical {
        open: Box::new(move |_, access| {
            let disc = Shared(Arc::clone(&sim));
            let transport: Box<dyn Scsi + Send> = match access {
                Access::ReadOnly => Box::new(disc),
                Access::ReadWrite => Box::new(Counted {
                    disc,
                    commands: Arc::clone(&seen),
                }),
            };
            Ok(Mmc::new(transport))
        }),
        ..bench.optical()
    };
    let io = Io {
        cancelled: Box::new(move || commands.load(Ordering::SeqCst) > 0),
        ..bench.io()
    };
    let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
    let deps = Deps {
        enumerate: &enumerate,
        io: &io,
    };
    let mut phases = Vec::new();
    let result = burn(&bench.job(), &optical, &deps, &mut |p| {
        phases.push(p.phase);
        Control::Continue
    });
    assert_eq!(code(result), Some(Code::Cancelled));
    assert!(!phases.contains(&Phase::Write), "{phases:?}");
    assert!(bench.run(&bench.job()).0.is_ok(), "the disc is still blank");
}
