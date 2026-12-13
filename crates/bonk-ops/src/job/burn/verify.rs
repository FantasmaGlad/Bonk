use std::path::PathBuf;

use bonk_core::write::{self as engine, Control, DEFAULT_CHUNK, Progress, VerifyError};
use bonk_hal::Access;
use bonk_optical::{BLOCK, Burner, Status};
use schemars::JsonSchema;
use serde::Serialize;

use super::disc::{DiscReader, refused};
use super::report::DriveInfo;
use super::{Optical, find, measure};
use crate::errors::Code;
use crate::job::source::ImageFile;
use crate::job::translate::guarded;
use crate::job::types::{Deps, JobError, SCHEMA_VERSION, SourceInfo, fail};

#[derive(Debug, Clone)]
pub struct DiscVerifyJob {
    pub drive: String,
    pub source: PathBuf,
    pub entry: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DiscVerifyDone {
    pub schema_version: u32,
    pub event: &'static str,
    pub drive: DriveInfo,
    pub source: SourceInfo,
    pub image_bytes: u64,
    pub disc_bytes: u64,
    pub sha256: String,
}

#[must_use]
pub fn is_optical_drive(id: &str, optical: &Optical) -> bool {
    (optical.drives)().is_ok_and(|drives| drives.iter().any(|drive| drive.id == id))
}

pub fn verify_disc(
    job: &DiscVerifyJob,
    optical: &Optical,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<DiscVerifyDone, JobError> {
    let drive = find(&job.drive, optical)?;
    let image = ImageFile::open(&job.source)?.entry(job.entry.clone());
    let measured = measure(&image, &job.source, deps, progress)?;
    let mut burner =
        (optical.open)(&drive, Access::ReadOnly).map_err(|e| refused(e, Code::DiscRefused))?;
    let disc_bytes = recorded_bytes(&mut burner)?;
    if disc_bytes < measured.bytes {
        return Err(fail(
            Code::VerifyMismatch,
            format!(
                "the disc holds {disc_bytes} bytes, fewer than the {} of the image",
                measured.bytes
            ),
        ));
    }
    let read = Read {
        start: 0,
        bytes: measured.bytes,
        failed: Code::ReadFailed,
    };
    compare(&mut burner, &read, &measured.sha256, deps, progress)?;
    Ok(DiscVerifyDone {
        schema_version: SCHEMA_VERSION,
        event: "result",
        drive: DriveInfo::from(&drive),
        source: measured.source,
        image_bytes: measured.bytes,
        disc_bytes,
        sha256: measured.sha256,
    })
}

fn recorded_bytes(burner: &mut Burner) -> Result<u64, JobError> {
    burner
        .wait_ready()
        .map_err(|e| refused(e, Code::DiscRefused))?;
    let disc = burner
        .disc_information()
        .map_err(|e| refused(e, Code::ReadFailed))?;
    if disc.status == Status::Empty {
        return Err(fail(
            Code::DiscRefused,
            "the disc is blank: nothing to compare",
        ));
    }
    let blocks = burner
        .recorded_blocks()
        .map_err(|e| refused(e, Code::ReadFailed))?;
    Ok(u64::from(blocks) * BLOCK as u64)
}

pub(super) struct Read {
    pub(super) start: u32,
    pub(super) bytes: u64,
    pub(super) failed: Code,
}

pub(super) fn compare(
    burner: &mut Burner,
    read: &Read,
    sha256: &str,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(), JobError> {
    let mut disc = DiscReader::new(burner, read.start, read.bytes);
    let mut report = guarded(deps, progress);
    let (bytes, actual) =
        engine::hash_source_ignoring(&mut disc, Some(read.bytes), DEFAULT_CHUNK, &[], &mut report)
            .map_err(|e| match e {
                VerifyError::Cancelled => fail(Code::Cancelled, e),
                VerifyError::Source(error) => {
                    fail(read.failed, format!("read-back failed: {error}"))
                }
                other => fail(read.failed, other),
            })?;
    if bytes == read.bytes && actual == sha256 {
        return Ok(());
    }
    let mismatch = VerifyError::Mismatch {
        expected: sha256.to_owned(),
        actual,
    };
    Err(fail(Code::VerifyMismatch, mismatch))
}
