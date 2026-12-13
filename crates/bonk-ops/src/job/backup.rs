use std::fs::{self, File, OpenOptions};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use bonk_core::write::{self as engine, Control, DEFAULT_CHUNK, Progress, SaveError, SaveReport};
use bonk_hal::{Access, Elevation, FilterOptions};
use schemars::JsonSchema;
use serde::Serialize;

use super::target::{OpenRequest, choose, open_target};
use super::translate::guarded;
use super::types::{Deps, JobError, SCHEMA_VERSION, Target, TargetInfo, TraceIo, fail};
use crate::errors::Code;

pub struct BackupJob {
    pub target: Target,
    pub destination: PathBuf,
    pub options: FilterOptions,
    pub trace_io: Option<TraceIo>,
    pub elevation: Elevation,
}

/// Result of a backup.
#[derive(Debug, Serialize, JsonSchema)]
pub struct BackupDone {
    pub schema_version: u32,
    pub event: &'static str,
    pub target: TargetInfo,
    /// The image file, read back and found identical to what the drive returned.
    pub destination: String,
    pub read: SaveReport,
    /// Volumes of the drive mounted during the read: one written meanwhile gives an inconsistent image.
    pub mounted: Vec<String>,
}

pub fn backup(
    job: &BackupJob,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<BackupDone, JobError> {
    let chosen = choose(&job.target, job.options, deps)?;
    let mounted = chosen.mounts.clone();
    refuse_destination_on_the_drive(&job.destination, &mounted)?;
    let request = OpenRequest {
        options: job.options,
        access: Access::ReadOnly,
        elevation: job.elevation,
        size_hint: None,
        trace_io: job.trace_io,
    };
    let (mut device, target, _) = open_target(chosen, &request, deps)?;
    let file = create(&job.destination)?;
    let mut report_progress = guarded(deps, progress);
    let saved = copy(&mut *device, file, &mut report_progress)
        .and_then(|read| read_back(&job.destination, &read, &mut report_progress).map(|()| read));
    match saved {
        Ok(read) => Ok(BackupDone {
            schema_version: SCHEMA_VERSION,
            event: "result",
            target,
            destination: job.destination.display().to_string(),
            read,
            mounted,
        }),
        Err(error) => {
            remove_partial(&job.destination);
            Err(error)
        }
    }
}

fn refuse_destination_on_the_drive(destination: &Path, mounts: &[String]) -> Result<(), JobError> {
    let folder = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    // Links resolved, and the path as typed: on Windows the resolved one is a verbatim path that no mount
    // point starts. A folder that cannot be read fails at creation, with the system's reason.
    let spellings = [
        Some(folder.to_path_buf()),
        std::path::absolute(folder).ok(),
        fs::canonicalize(folder).ok(),
    ];
    let on_the_drive = |mount: &&String| {
        spellings
            .iter()
            .flatten()
            .any(|path| path.starts_with(mount))
    };
    match mounts.iter().find(on_the_drive) {
        Some(mount) => Err(fail(
            Code::TargetRefused,
            format!(
                "{} is on the drive to back up (mounted at {mount}): choose a file on another disk",
                destination.display()
            ),
        )),
        None => Ok(()),
    }
}

pub(super) fn create(destination: &Path) -> Result<File, JobError> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|error| {
            fail(
                Code::OutputFailed,
                format!("{}: {error}", destination.display()),
            )
        })
}

pub(super) fn copy(
    device: &mut dyn bonk_core::BlockDevice,
    file: File,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<SaveReport, JobError> {
    let mut out = BufWriter::with_capacity(DEFAULT_CHUNK, file);
    let read = engine::save_device(device, &mut out, DEFAULT_CHUNK, progress).map_err(map_save)?;
    out.into_inner()
        .map_err(|error| error.into_error())
        .and_then(|file| file.sync_all())
        .map_err(|error| map_save(SaveError::Output(error)))?;
    Ok(read)
}

fn map_save(error: SaveError) -> JobError {
    let code = match &error {
        SaveError::Device(_) => Code::ReadFailed,
        SaveError::Output(_) => Code::OutputFailed,
        SaveError::Cancelled => Code::Cancelled,
    };
    fail(code, error)
}

pub(super) fn read_back(
    destination: &Path,
    read: &SaveReport,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(), JobError> {
    let unreadable = |error: &dyn std::fmt::Display| {
        fail(
            Code::OutputFailed,
            format!("{}: read-back failed: {error}", destination.display()),
        )
    };
    let mut file = File::open(destination).map_err(|e| unreadable(&e))?;
    let (bytes, sha256) =
        engine::hash_source_ignoring(&mut file, Some(read.bytes), DEFAULT_CHUNK, &[], progress)
            .map_err(|error| match error {
                engine::VerifyError::Cancelled => fail(Code::Cancelled, "backup cancelled"),
                other => unreadable(&other),
            })?;
    if bytes == read.bytes && sha256 == read.sha256 {
        return Ok(());
    }
    Err(fail(
        Code::VerifyMismatch,
        format!(
            "{}: the file read back differs from what the drive returned (expected SHA-256 {}, read {sha256})",
            destination.display(),
            read.sha256
        ),
    ))
}

pub(super) fn remove_partial(destination: &Path) {
    if let Err(error) = fs::remove_file(destination) {
        log::warn!(
            target: "bonk::backup",
            error = error.to_string().as_str();
            "partial image file not removed"
        );
    }
}
