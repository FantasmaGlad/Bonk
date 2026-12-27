// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use bonk_hal::{Disk, EnumerateError};
use bonk_optical::sim::Sim;

use super::bench::*;
use super::*;

struct Copy {
    bench: Bench,
    file: PathBuf,
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

impl Copy {
    fn new(sim: Sim, name: &str) -> Self {
        let bench = Bench::new(sim, name, &image(5000));
        let file = bench.image.with_extension("backup.iso");
        let _ = std::fs::remove_file(&file);
        Self { bench, file }
    }

    fn burned(name: &str) -> Self {
        let copy = Self::new(Sim::blank(CD_R, CD_R_BLOCKS), name);
        let job = BurnJob {
            verify: false,
            ..copy.bench.job()
        };
        copy.bench.run(&job).0.unwrap();
        copy.bench.opened.borrow_mut().clear();
        copy
    }

    fn run(&self, stop: bool) -> Result<DiscBackupDone, JobError> {
        let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
        let io = self.bench.io();
        let deps = Deps {
            enumerate: &enumerate,
            io: &io,
        };
        let job = DiscBackupJob {
            drive: DRIVE_ID.to_owned(),
            destination: self.file.clone(),
        };
        let control = if stop {
            Control::Cancel
        } else {
            Control::Continue
        };
        backup_disc(&job, &self.bench.optical(), &deps, &mut |_| control)
    }
}

fn exists(path: &Path) -> bool {
    path.try_exists().unwrap()
}

#[test]
fn a_burned_cd_is_copied_without_its_run_out_blocks_and_read_back() {
    let copy = Copy::burned("backup-copy");
    let done = copy.run(false).unwrap();
    let mut expected = image(5000);
    expected.resize(3 * 2048, 0);
    assert_eq!(std::fs::read(&copy.file).unwrap(), expected);
    assert_eq!(done.event, "result");
    assert_eq!(done.drive.id, DRIVE_ID);
    assert_eq!(done.read.bytes, 3 * 2048);
    assert_eq!(done.destination, copy.file.display().to_string());
    assert_eq!(*copy.bench.opened.borrow(), [Access::ReadOnly]);
}

#[test]
fn an_existing_file_is_never_replaced() {
    let copy = Copy::burned("backup-existing");
    std::fs::write(&copy.file, b"kept").unwrap();
    assert_eq!(
        copy.run(false).err().map(|e| e.code),
        Some(Code::OutputFailed)
    );
    assert_eq!(std::fs::read(&copy.file).unwrap(), b"kept");
}

#[test]
fn a_blank_disc_is_refused_before_any_file_is_made() {
    let copy = Copy::new(Sim::blank(CD_R, CD_R_BLOCKS), "backup-blank");
    assert_eq!(
        copy.run(false).err().map(|e| e.code),
        Some(Code::DiscRefused)
    );
    assert!(!exists(&copy.file));
}

#[test]
fn a_cancelled_copy_leaves_no_partial_file() {
    let copy = Copy::burned("backup-cancelled");
    assert_eq!(copy.run(true).err().map(|e| e.code), Some(Code::Cancelled));
    assert!(!exists(&copy.file));
}
