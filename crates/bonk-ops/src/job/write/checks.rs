// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use bonk_core::analysis::{self, ImageReport};
use bonk_core::codec::Format;
use bonk_core::route::Refusal;
use bonk_core::write::{self as engine, Control, DEFAULT_CHUNK, Progress, VerifyError};
use bonk_hal::{FilterOptions, evaluate};

use crate::errors::Code;
use crate::job::source::ImageFile;
use crate::job::target::Chosen;
use crate::job::translate::{guarded, map_verify_error};
use crate::job::types::{Deps, JobError, SourceInfo, Target, WriteMode, fail};

use super::*;

pub(in crate::job) fn confirm(job: &WriteJob, chosen: &Chosen) -> Result<(), JobError> {
    require_confirmation("write", job.yes || job.force)?;
    confirm_internal(chosen, job.options, job.force, ERASED)
}

pub(in crate::job) const ERASED: &str = "all its data would be erased";

pub(in crate::job) fn require_confirmation(
    operation: &str,
    confirmed: bool,
) -> Result<(), JobError> {
    if confirmed {
        return Ok(());
    }
    Err(fail(
        Code::ConfirmationRequired,
        format!(
            "{operation} without confirmation: add --yes or --force (or describe the operation with --dry-run)"
        ),
    ))
}

pub(in crate::job) fn require_yes(operation: &str, yes: bool) -> Result<(), JobError> {
    if yes {
        Ok(())
    } else {
        Err(fail(
            Code::ConfirmationRequired,
            format!("{operation} without confirmation: add --yes"),
        ))
    }
}

pub(in crate::job) fn rehearse(
    image_file: &ImageFile,
    image: &ImageReport,
    available: Option<u64>,
    mode: WriteMode,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<Content, JobError> {
    let (mut source, info) = image_file.decoded()?;
    let mut report = guarded(deps, progress);
    let (len, sha256) =
        engine::hash_source_ignoring(&mut source.reader, None, DEFAULT_CHUNK, &[], &mut report)
            .map_err(|e| map_verify_error(e, info.format))?;
    refuse_if_too_large(Some(len), available)?;
    check_complete(image, len, mode)?;
    Ok(Content {
        bytes: Some(len),
        sha256: Some(sha256),
    })
}

pub(in crate::job) fn refuse_changed_image(
    write: &engine::WriteReport,
    checked: &Content,
) -> Result<(), JobError> {
    let same = checked.bytes.is_none_or(|bytes| bytes == write.bytes)
        && checked
            .sha256
            .as_ref()
            .is_none_or(|sha256| *sha256 == write.sha256);
    if same {
        return Ok(());
    }
    Err(changed_image(&format!(
        "{} bytes written, SHA-256 {}",
        write.bytes, write.sha256
    )))
}

pub(in crate::job) fn changed_image(found: &str) -> JobError {
    fail(
        Code::VerifyMismatch,
        format!(
            "the image changed between its check and the write: {found}; start again once nothing else writes to it"
        ),
    )
}

pub(in crate::job) fn check_sha256(
    image: &ImageFile,
    path: &Path,
    expected: &str,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(), JobError> {
    let expected = normalize_sha256(expected)?;
    let actual = file_sha256(image, path, deps, progress)?;
    if actual == expected {
        Ok(())
    } else {
        Err(fail(
            Code::SourceHashMismatch,
            format!("{}: expected {expected}, computed {actual}", path.display()),
        ))
    }
}

pub(in crate::job) fn recheck_sha256(
    image: &ImageFile,
    path: &Path,
    expected: &str,
    written: Option<(Format, &str)>,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(), JobError> {
    let expected = normalize_sha256(expected)?;
    let actual = match written {
        Some((Format::Raw, sha256)) => sha256.to_owned(),
        _ => file_sha256(image, path, deps, progress).map_err(|error| match error.code {
            Code::Cancelled => fail(
                Code::Cancelled,
                "cancelled while the image was read again: written, not confirmed to match the given SHA-256",
            ),
            _ => error,
        })?,
    };
    if actual == expected {
        Ok(())
    } else {
        Err(changed_image(&format!(
            "SHA-256 {actual}, {expected} expected"
        )))
    }
}

fn file_sha256(
    image: &ImageFile,
    path: &Path,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<String, JobError> {
    let mut report = guarded(deps, progress);
    engine::hash_stream(
        &mut image.raw(),
        Some(image.size()),
        DEFAULT_CHUNK,
        &mut report,
    )
    .map_err(|e| match e {
        VerifyError::Cancelled => fail(Code::Cancelled, e),
        _ => fail(Code::SourceUnreadable, format!("{}: {e}", path.display())),
    })
}

pub(in crate::job) fn analyze_source(
    image: &ImageFile,
    path: &Path,
    real_len: Option<u64>,
) -> Result<(ImageReport, Vec<u8>), JobError> {
    use std::io::Read;

    let (source, _) = image.decoded()?;
    let mut head = Vec::new();
    source
        .reader
        .take(analysis::HEAD_LEN as u64)
        .read_to_end(&mut head)
        .map_err(|e| {
            fail(
                Code::DecompressionFailed,
                format!("{}: {e}", path.display()),
            )
        })?;
    if head.is_empty() {
        return Err(fail(
            Code::SourceUnreadable,
            format!("{}: empty image", path.display()),
        ));
    }
    Ok((analysis::analyze(&head, real_len), head))
}

pub(in crate::job) fn refusal_code(refusal: &Refusal) -> Code {
    match refusal {
        Refusal::Truncated { .. } => Code::ImageTruncated,
        Refusal::NoDiskBoot { .. }
        | Refusal::NoStructure
        | Refusal::ExtractNeedsPlainIso
        | Refusal::NotWindows
        | Refusal::NotHybrid(_) => Code::ImageNotBootable,
    }
}

pub(in crate::job) fn refused(refusal: Refusal) -> JobError {
    fail(refusal_code(&refusal), refusal.to_string())
}

pub(in crate::job) fn needed_bytes(
    source: &SourceInfo,
    image: &ImageReport,
    mode: WriteMode,
) -> Option<u64> {
    source
        .size_bytes
        .or(image.declared_bytes.filter(|_| mode != WriteMode::Raw))
}

pub(in crate::job) fn check_complete(
    image: &ImageReport,
    written: u64,
    mode: WriteMode,
) -> Result<(), JobError> {
    let Some(declared) = image.declared_bytes.filter(|declared| written < *declared) else {
        return Ok(());
    };
    let message = format!(
        "the decompressed image is {written} bytes and declares {declared}: the drive is incomplete"
    );
    match mode {
        WriteMode::Auto | WriteMode::Extract | WriteMode::Hybrid => {
            Err(fail(Code::ImageTruncated, message))
        }
        WriteMode::Raw => {
            log::warn!(target: "bonk::write", reason = message.as_str(); "written anyway: raw mode");
            Ok(())
        }
    }
}

pub(in crate::job) fn confirm_internal(
    chosen: &Chosen,
    options: FilterOptions,
    force: bool,
    consequence: &str,
) -> Result<(), JobError> {
    let Some(disk) = chosen.disk() else {
        return Ok(());
    };
    if !evaluate(disk, options).is_internal() {
        return Ok(());
    }
    if force {
        log::warn!(target: "bonk::write", path = disk.path.as_str(), model = disk.model.as_str(), consequence = consequence; "internal disk: --force given");
        return Ok(());
    }
    Err(fail(
        Code::InternalConfirmationRequired,
        format!(
            "{} ({}) is an internal disk: {consequence}. Add --force to confirm",
            disk.path, disk.model
        ),
    ))
}

pub(in crate::job) fn refuse_if_too_large(
    needed: Option<u64>,
    available: Option<u64>,
) -> Result<(), JobError> {
    if let (Some(needed), Some(available)) = (needed, available)
        && needed > available
    {
        return Err(fail(
            Code::SourceTooLarge,
            format!("the image is {needed} bytes, the target {available} bytes"),
        ));
    }
    Ok(())
}

pub(in crate::job) fn refuse_source_as_target(job: &WriteJob) -> Result<(), JobError> {
    match &job.target {
        Target::Image { path, .. } if bonk_hal::same_file(path, &job.source) => Err(fail(
            Code::InvalidArgument,
            format!(
                "{} is the image itself: choose another target file",
                path.display()
            ),
        )),
        _ => Ok(()),
    }
}
