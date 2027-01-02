// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Instant;

use bonk_core::write::{Control, CopyNumber, Phase, Progress};
use bonk_optical::{BurnOptions, Burned, Burner, Fit, OpticalError};

use super::access::untouched;
use super::disc::{refused, shown};
use super::report::{BurnDone, BurnedTrack};
use super::verify::{Read, compare};
use crate::errors::Code;
use crate::job::advance::reading_back;
use crate::job::source::ImageFile;
use crate::job::translate::guarded;
use crate::job::types::{Deps, JobError, fail};

pub(super) struct Copies<'a> {
    pub(super) burner: &'a mut Burner,
    pub(super) image: &'a ImageFile,
    pub(super) options: BurnOptions,
    pub(super) verify: bool,
    pub(super) deps: &'a Deps<'a>,
}

impl Copies<'_> {
    pub(super) fn burn(
        &mut self,
        done: &mut BurnDone,
        progress: &mut dyn FnMut(&Progress) -> Control,
    ) -> Result<(), JobError> {
        let of = done.copies.asked;
        let mut erase = done.disc.erase;
        for number in 1..=of {
            let copy = CopyNumber { number, of };
            if number > 1 {
                erase = self.next(copy, done, progress)?.erases;
            }
            let mut tagged = |p: &Progress| {
                progress(&Progress {
                    copy: (of > 1).then_some(copy),
                    ..p.clone()
                })
            };
            let burned = self
                .one(done, erase, &mut tagged)
                .map_err(|e| numbered(e, copy))?;
            done.burned = Some(BurnedTrack::from(burned));
            done.verified = self.verify && !self.options.test;
            done.copies.burned = number;
        }
        Ok(())
    }

    fn one(
        &mut self,
        done: &BurnDone,
        erase: bool,
        progress: &mut dyn FnMut(&Progress) -> Control,
    ) -> Result<Burned, JobError> {
        let (mut source, _) = self.image.decoded()?;
        let options = BurnOptions {
            erase,
            ..self.options
        };
        self.burner
            .check(done.image_bytes, options)
            .map_err(|e| refused(e, Code::WriteFailed))?;
        if (self.deps.io.cancelled)() {
            return Err(untouched());
        }
        let burned = self
            .burner
            .burn(
                &mut source.reader,
                done.image_bytes,
                options,
                &mut shown(done.image_bytes, progress),
            )
            .map_err(|e| refused(e, Code::WriteFailed))?;
        if self.verify && !self.options.test {
            reading_back(done.image_bytes, progress);
            let read = Read {
                start: burned.start,
                bytes: done.image_bytes,
                failed: Code::WriteFailed,
            };
            compare(self.burner, &read, &done.sha256, self.deps, progress)?;
        }
        Ok(burned)
    }

    fn next(
        &mut self,
        copy: CopyNumber,
        done: &BurnDone,
        progress: &mut dyn FnMut(&Progress) -> Control,
    ) -> Result<Fit, JobError> {
        let started = Instant::now();
        let stops = progress(&awaited(copy, started)) == Control::Cancel;
        let ejected = self.burner.eject().map_err(|e| drive_failed(e, copy))?;
        if !ejected {
            log::info!("the drive cannot eject: swap the disc by hand");
        }
        if stops || (self.deps.io.cancelled)() {
            return Err(stopped(copy));
        }
        let mut report = guarded(self.deps, progress);
        let mut insert = || report(&awaited(copy, started)) == Control::Continue;
        let mut reason = String::new();
        let mut waiting = |error: &OpticalError| {
            let now = error.to_string();
            if now != reason {
                log::info!("copy {} of {}: {now}", copy.number, copy.of);
                reason = now;
            }
            insert()
        };
        self.burner
            .next_disc(done.image_bytes, self.options, &mut waiting)
            .map_err(|e| drive_failed(e, copy))?
            .ok_or_else(|| stopped(copy))
    }
}

fn awaited(copy: CopyNumber, started: Instant) -> Progress {
    let elapsed = started.elapsed().as_millis();
    Progress {
        phase: Phase::Insert,
        bytes_done: 0,
        bytes_total: None,
        bytes_per_second: 0.0,
        elapsed_ms: u64::try_from(elapsed).unwrap_or(u64::MAX),
        copy: Some(copy),
    }
}

fn stopped(copy: CopyNumber) -> JobError {
    let burned = copy.number - 1;
    let message = format!(
        "cancelled while waiting for a blank disc: {burned} of {} copies burned",
        copy.of
    );
    fail(Code::Cancelled, message)
}

fn drive_failed(error: OpticalError, copy: CopyNumber) -> JobError {
    numbered(refused(error, Code::WriteFailed), copy)
}

fn numbered(error: JobError, copy: CopyNumber) -> JobError {
    if copy.of == 1 {
        return error;
    }
    let message = format!("copy {} of {}: {}", copy.number, copy.of, error.message);
    JobError { message, ..error }
}
