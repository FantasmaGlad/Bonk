mod access;
mod disc;
mod report;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use bonk_core::write::{self as engine, Control, DEFAULT_CHUNK, Progress, VerifyError};
use bonk_hal::awake::{self, Awake};
use bonk_hal::{Access, Elevation};
use bonk_optical::{Burned, Burner, Drive, OpticalError};

use super::source::ImageFile;
use super::translate::{guarded, map_verify_error};
use super::types::{Deps, JobError, fail};
use super::write::{analyze_source, check_sha256, require_yes};
use crate::errors::Code;
use disc::{DiscReader, refused, shown};
pub use report::*;

const WRITE_ONCE_LOST: &str = "an interrupted burn leaves a write-once disc unusable";

pub type DrivesFn = Box<dyn Fn() -> Result<Vec<Drive>, OpticalError>>;
pub type OpenDriveFn = Box<dyn Fn(&Drive, Access) -> Result<Burner, OpticalError>>;
pub type AwakeFn = Box<dyn Fn(&str) -> Awake>;

pub struct Optical {
    pub drives: DrivesFn,
    pub open: OpenDriveFn,
    pub awake: AwakeFn,
}

impl Optical {
    #[must_use]
    pub fn system() -> Self {
        Self {
            drives: Box::new(bonk_optical::drives),
            open: Box::new(bonk_optical::open),
            awake: Box::new(awake::keep_awake),
        }
    }
}

impl Default for Optical {
    fn default() -> Self {
        Self {
            drives: Box::new(|| Ok(Vec::new())),
            open: Box::new(|_, _| Err(OpticalError::Unsupported)),
            awake: Box::new(|_| Awake::none()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BurnJob {
    pub drive: String,
    pub source: PathBuf,
    pub expected_sha256: Option<String>,
    pub verify: bool,
    pub erase: bool,
    pub dry_run: bool,
    pub yes: bool,
    pub elevation: Elevation,
}

pub fn burn(
    job: &BurnJob,
    optical: &Optical,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<BurnDone, JobError> {
    let drive = find(&job.drive, optical)?;
    if !job.dry_run {
        require_yes("burn", job.yes).map_err(|refusal| {
            fail(
                refusal.code,
                format!("{}; {WRITE_ONCE_LOST}", refusal.message),
            )
        })?;
    }
    let image = ImageFile::open(&job.source)?;
    if let Some(expected) = &job.expected_sha256 {
        check_sha256(&image, &job.source, expected, deps, progress)?;
    }
    let measured = measure(&image, &job.source, deps, progress)?;
    let fit = access::check(&drive, measured.bytes, job.erase, optical)?;
    let mut done = BurnDone::new(job, &drive, fit, measured);
    if job.dry_run {
        return Ok(done);
    }
    let (mut burner, unmounted) = access::open_to_burn(&drive, job.elevation, optical, deps)?;
    done.unmounted = unmounted;
    let awake = (optical.awake)("Burning a disc");
    done.sleep_blocked = awake.is_held();
    let burned = write_disc(&mut burner, &image, &done, progress)?;
    done.burned = Some(BurnedTrack::from(burned));
    if job.verify {
        read_back(&mut burner, burned, &done, deps, progress)?;
        done.verified = true;
    }
    done.tray = Some(Tray::from(burner.reload()));
    Ok(done)
}

pub fn optical_drives(optical: &Optical) -> Result<Vec<DriveInfo>, JobError> {
    match (optical.drives)() {
        Ok(drives) => Ok(drives.iter().map(DriveInfo::from).collect()),
        Err(OpticalError::Unsupported) => Ok(Vec::new()),
        Err(error) => Err(refused(error, Code::EnumerationFailed)),
    }
}

pub fn disc_takes(id: &str, bytes: u64, erase: bool, optical: &Optical) -> Result<(), JobError> {
    let drive = find(id, optical)?;
    access::check(&drive, bytes, erase, optical).map(|_| ())
}

pub fn disc_room(id: &str, optical: &Optical) -> Result<Option<u64>, JobError> {
    let drive = find(id, optical)?;
    Ok(access::room(&drive, optical))
}

fn find(id: &str, optical: &Optical) -> Result<Drive, JobError> {
    let mut drives = (optical.drives)().map_err(|e| refused(e, Code::EnumerationFailed))?;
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

fn write_disc(
    burner: &mut Burner,
    image: &ImageFile,
    done: &BurnDone,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<Burned, JobError> {
    let (mut source, _) = image.decoded()?;
    let (bytes, erase) = (done.image_bytes, done.disc.erase);
    let mut report = shown(bytes, erase, progress);
    burner
        .burn(&mut source.reader, bytes, erase, &mut report)
        .map_err(|e| refused(e, Code::WriteFailed))
}

fn read_back(
    burner: &mut Burner,
    burned: Burned,
    done: &BurnDone,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(), JobError> {
    let mut disc = DiscReader::new(burner, burned.start, done.image_bytes);
    let mut report = guarded(deps, progress);
    let (bytes, sha256) = engine::hash_source_ignoring(
        &mut disc,
        Some(done.image_bytes),
        DEFAULT_CHUNK,
        &[],
        &mut report,
    )
    .map_err(|e| match e {
        VerifyError::Cancelled => fail(Code::Cancelled, e),
        VerifyError::Source(read) => fail(Code::WriteFailed, format!("read-back failed: {read}")),
        other => fail(Code::WriteFailed, other),
    })?;
    if bytes == done.image_bytes && sha256 == done.sha256 {
        return Ok(());
    }
    let mismatch = VerifyError::Mismatch {
        expected: done.sha256.clone(),
        actual: sha256,
    };
    Err(fail(Code::VerifyMismatch, mismatch))
}
