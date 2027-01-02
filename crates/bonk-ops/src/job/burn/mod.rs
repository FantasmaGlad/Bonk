// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod access;
mod backup;
#[cfg(test)]
mod backup_tests;
#[cfg(test)]
mod bench;
#[cfg(test)]
mod changed_tests;
mod copies;
#[cfg(test)]
mod copies_tests;
mod disc;
#[cfg(test)]
mod guard_tests;
mod refusal;
mod report;
#[cfg(test)]
mod stop_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trial_tests;
mod usb;
mod verify;
#[cfg(test)]
mod verify_tests;

use std::path::{Path, PathBuf};

use bonk_core::write::{self as engine, Control, DEFAULT_CHUNK, Phase, Progress};
use bonk_hal::{Access, Elevation};
pub use bonk_optical::{BurnOptions, OptionRefusal, test_discs};
use bonk_optical::{Burner, Drive, OpticalError};

use super::source::ImageFile;
use super::translate::{guarded, map_verify_error};
use super::types::{Deps, JobError, fail};
use super::write::{analyze_source, check_sha256, recheck_sha256, require_yes};
use crate::errors::Code;
pub use backup::{DiscBackupDone, DiscBackupJob, backup_disc};
use copies::Copies;
use disc::refused;
pub use refusal::BurnRefusal;
pub use report::*;
pub use usb::{UsbBurner, UsbDisc, usb_burner};
pub use verify::{DiscReference, DiscVerifyDone, DiscVerifyJob, is_optical_drive, verify_disc};

const WRITE_ONCE_LOST: &str = "an interrupted burn leaves a write-once disc unusable";

pub type DrivesFn = Box<dyn Fn() -> Result<Vec<Drive>, OpticalError>>;
pub type OpenDriveFn = Box<dyn Fn(&Drive, Access) -> Result<Burner, OpticalError>>;

pub struct Optical {
    pub drives: DrivesFn,
    pub open: OpenDriveFn,
}

impl Optical {
    #[must_use]
    pub fn system() -> Self {
        Self {
            drives: Box::new(bonk_optical::drives),
            open: Box::new(bonk_optical::open),
        }
    }
}

impl Default for Optical {
    fn default() -> Self {
        Self {
            drives: Box::new(|| Ok(Vec::new())),
            open: Box::new(|_, _| Err(OpticalError::Unsupported)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BurnJob {
    pub drive: String,
    pub source: PathBuf,
    pub expected_sha256: Option<String>,
    pub verify: bool,
    pub erase: bool,
    pub test: bool,
    pub speed: Option<u16>,
    pub copies: u16,
    pub dry_run: bool,
    pub yes: bool,
    pub elevation: Elevation,
}

impl BurnJob {
    #[must_use]
    pub const fn options(&self) -> BurnOptions {
        BurnOptions {
            erase: self.erase,
            test: self.test,
            speed: self.speed,
        }
    }
}

pub fn burn(
    job: &BurnJob,
    optical: &Optical,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<BurnDone, JobError> {
    let options = checked(job)?;
    let drives = listed(optical)?;
    let drive = access::told_apart(&named(&job.drive, drives.clone())?, drives)?;
    if !job.dry_run {
        confirmed(job)?;
    }
    let image = ImageFile::open(&job.source)?;
    if let Some(expected) = &job.expected_sha256 {
        check_sha256(&image, &job.source, expected, deps, progress)?;
    }
    let measured = measure(&image, &job.source, deps, progress)?;
    let fit = access::check(&drive, measured.bytes, options, optical)?;
    let mut done = BurnDone::new(job, &drive, fit, measured);
    if job.dry_run {
        return Ok(done);
    }
    let (mut burner, unmounted) = access::open_to_burn(&drive, job.elevation, optical, deps)?;
    done.unmounted = unmounted;
    let awake = (deps.io.awake)("Burning a disc");
    done.sleep_blocked = awake.is_held();
    let mut copies = Copies {
        burner: &mut burner,
        image: &image,
        options,
        verify: job.verify,
        deps,
    };
    copies.burn(&mut done, progress)?;
    if let Some(expected) = &job.expected_sha256 {
        let read_back = done
            .verified
            .then_some((done.source.format, done.sha256.as_str()));
        if read_back.is_none() {
            let _ = progress(&Progress::begun(Phase::Source, Some(image.size())));
        }
        recheck_sha256(&image, &job.source, expected, read_back, deps, progress)?;
    }
    if !job.test {
        done.tray = Some(Tray::from(burner.reload()));
    }
    Ok(done)
}

fn checked(job: &BurnJob) -> Result<BurnOptions, JobError> {
    let options = job.options();
    match BurnRefusal::of(options, job.copies, None) {
        Some(refusal) => Err(fail(Code::InvalidArgument, refusal)),
        None => Ok(options),
    }
}

fn confirmed(job: &BurnJob) -> Result<(), JobError> {
    require_yes("burn", job.yes).map_err(|refusal| {
        if job.test {
            refusal
        } else {
            fail(
                refusal.code,
                format!("{}; {WRITE_ONCE_LOST}", refusal.message),
            )
        }
    })
}

pub fn optical_drives(optical: &Optical) -> Result<Vec<DriveInfo>, JobError> {
    match (optical.drives)() {
        Ok(drives) => Ok(drives.iter().map(DriveInfo::from).collect()),
        Err(OpticalError::Unsupported) => Ok(Vec::new()),
        Err(error) => Err(refused(error, Code::EnumerationFailed)),
    }
}

pub fn disc_takes(
    id: &str,
    bytes: u64,
    options: BurnOptions,
    optical: &Optical,
) -> Result<(), JobError> {
    let drive = find(id, optical)?;
    access::check(&drive, bytes, options, optical).map(|_| ())
}

pub fn disc_room(id: &str, optical: &Optical) -> Result<Option<u64>, JobError> {
    let drive = find(id, optical)?;
    Ok(access::room(&drive, optical))
}

fn listed(optical: &Optical) -> Result<Vec<Drive>, JobError> {
    (optical.drives)().map_err(|e| refused(e, Code::EnumerationFailed))
}

fn find(id: &str, optical: &Optical) -> Result<Drive, JobError> {
    named(id, listed(optical)?)
}

fn named(id: &str, mut drives: Vec<Drive>) -> Result<Drive, JobError> {
    if let Some(at) = drives.iter().position(|drive| drive.id == id) {
        return Ok(drives.swap_remove(at));
    }
    let known: Vec<String> = drives
        .iter()
        .map(|drive| format!("{} ({}, {})", drive.id, drive.path, drive.model))
        .collect();
    let message = if known.is_empty() {
        format!("no optical drive {id}: none detected")
    } else {
        format!("no optical drive {id}; detected: {}", known.join("; "))
    };
    Err(fail(Code::DiskNotFound, message))
}

fn measure(
    image: &ImageFile,
    path: &Path,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<Measured, JobError> {
    let (mut source, info) = image.decoded()?;
    let mut report = guarded(deps, progress);
    let (bytes, sha256) = engine::hash_decoded(
        &mut source.reader,
        info.size_bytes,
        DEFAULT_CHUNK,
        &mut report,
    )
    .map_err(|e| map_verify_error(e, info.format))?;
    let (analysis, _) = analyze_source(image, path, Some(bytes))?;
    Ok(Measured {
        source: info,
        image: analysis,
        bytes,
        sha256,
    })
}
