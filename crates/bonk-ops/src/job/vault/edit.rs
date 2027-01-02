// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use bonk_core::format::FormatError;
use bonk_core::iso9660::Iso;
use bonk_core::vault;
use bonk_core::write::{Control, PacedFlush, Phase, Progress};
use bonk_hal::{Elevation, FilterOptions};
use schemars::JsonSchema;
use serde::Serialize;

use crate::errors::Code;
use crate::job::advance::Advance;
use crate::job::target::keep_awake;
use crate::job::translate::guarded;
use crate::job::translate::support_lost;
use crate::job::types::{Deps, JobError, SCHEMA_VERSION, Target, TargetInfo, TraceIo, fail};
use crate::job::verify::drop_cache_before_verify;
use crate::job::write::{announce, changed_image, require_confirmation};

use super::*;

pub struct VaultAddJob {
    pub target: Target,
    pub source: std::path::PathBuf,
    pub expected_sha256: Option<String>,
    pub name: Option<String>,
    pub options: FilterOptions,
    pub trace_io: Option<TraceIo>,
    pub yes: bool,
    pub force: bool,
    pub elevation: Elevation,
    pub families: Vec<vault::VaultFamily>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct VaultAddDone {
    pub schema_version: u32,
    pub event: &'static str,
    pub target: TargetInfo,
    /// Name at the root of the data partition.
    pub name: String,
    pub size_bytes: u64,
    /// Identifier of the vault family the menu starts it as: `debian_live`, `ubuntu`, `arch`.
    pub family: String,
    pub family_name: String,
    /// The processor it starts on; the vault menu lists the others after this machine's.
    pub arch: vault::IsoArch,
    pub sha256: String,
    /// Read back from the drive after the cache was dropped.
    pub verified: bool,
}

pub struct VaultRemoveJob {
    pub target: Target,
    pub name: String,
    pub options: FilterOptions,
    pub trace_io: Option<TraceIo>,
    pub yes: bool,
    pub force: bool,
    pub elevation: Elevation,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct VaultRemoveDone {
    pub schema_version: u32,
    pub event: &'static str,
    pub target: TargetInfo,
    pub name: String,
    pub freed_bytes: u64,
}

pub(super) fn edit_error(error: FormatError) -> JobError {
    match error {
        FormatError::Device(device) => {
            support_lost(&device).unwrap_or_else(|| fail(Code::WriteFailed, device))
        }
        FormatError::Name(what) => fail(Code::VaultEntry, what),
        FormatError::TooLarge(what) => fail(Code::VaultNoRoom, what),
        FormatError::Source(err) if err.kind() == std::io::ErrorKind::Interrupted => fail(
            Code::Cancelled,
            "cancelled during the copy: the vault holds what it held before",
        ),
        FormatError::Source(err) => fail(Code::SourceUnreadable, err),
        FormatError::Invalid(_) => fail(Code::NotAVault, error),
        other => fail(Code::WriteFailed, other),
    }
}

pub(super) fn read_back_error(error: FormatError, what: &str) -> JobError {
    match error {
        FormatError::Device(device) => support_lost(&device).unwrap_or_else(|| {
            fail(
                Code::WriteFailed,
                format!("{what} could not be read back: {device}"),
            )
        }),
        FormatError::Source(err) if err.kind() == std::io::ErrorKind::Interrupted => fail(
            Code::Cancelled,
            format!("cancelled while reading back: {what} is on the vault, not verified"),
        ),
        other => fail(Code::VerifyMismatch, other),
    }
}

fn flush(device: &mut dyn BlockDevice) -> Result<(), JobError> {
    device
        .flush()
        .map_err(|error| edit_error(FormatError::Device(error)))
}

pub(super) fn vault_name(path: &Path, name: Option<&str>) -> Result<String, JobError> {
    let given = name
        .or_else(|| path.file_name().and_then(|name| name.to_str()))
        .ok_or_else(|| {
            fail(
                Code::IsoNotForVault,
                format!("{}: no file name", path.display()),
            )
        })?;
    if !given.to_ascii_lowercase().ends_with(".iso") {
        return Err(fail(
            Code::IsoNotForVault,
            format!("{given}: the vault menu only lists files ending in .iso"),
        ));
    }
    let mut name = given.replace(' ', "_");
    let extension = name.len() - ".iso".len();
    if !matches!(&name[extension..], ".iso" | ".ISO") {
        name.replace_range(extension.., ".iso");
    }
    if name != given {
        log::info!(target: "bonk::vault", given = given, kept = name.as_str(); "name written as the vault menu lists it");
    }
    Ok(name)
}

pub(super) fn vault_source(
    path: &Path,
    name: Option<&str>,
    families: &[vault::VaultFamily],
) -> Result<(String, u64, vault::IsoKind), JobError> {
    let name = vault_name(path, name)?;
    let file = std::fs::File::open(path)
        .map_err(|e| fail(Code::SourceUnreadable, format!("{}: {e}", path.display())))?;
    let size = file
        .metadata()
        .map_err(|e| fail(Code::SourceUnreadable, format!("{}: {e}", path.display())))?
        .len();
    let mut iso = Iso::open(std::io::BufReader::new(file))
        .map_err(|e| fail(Code::IsoNotForVault, format!("{name}: {e}")))?;
    let kind = vault::iso_kind(&mut iso, families)
        .map_err(|e| fail(Code::IsoNotForVault, format!("{name}: {e}")))?
        .ok_or_else(|| not_started(&name, iso.label(), families))?;
    Ok((name, size, kind))
}

const COMMON_WORDS: [&str; 6] = ["linux", "live", "installer", "derivative", "based", "and"];

fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .map(str::to_ascii_lowercase)
        .filter(|word| !word.is_empty() && !COMMON_WORDS.contains(&word.as_str()))
}

pub(super) fn not_started(name: &str, label: &str, families: &[vault::VaultFamily]) -> JobError {
    let image: Vec<String> = words(name).chain(words(label)).collect();
    let of_this_system = |family: &&vault::VaultFamily| {
        words(&family.name).any(|word| image.iter().any(|part| part.starts_with(&word)))
    };
    let started = families.iter().find(of_this_system).map_or_else(
        || {
            let mut known: Vec<&str> = Vec::new();
            for family in families {
                if !known.contains(&family.name.as_str()) {
                    known.push(&family.name);
                }
            }
            format!("it starts {}", known.join(", "))
        },
        |family| format!("for this system it starts {}", family.name),
    );
    fail(
        Code::IsoNotForVault,
        format!("{name}: the vault does not start this image; {started}"),
    )
}

pub fn vault_add(
    job: &VaultAddJob,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<VaultAddDone, JobError> {
    let (name, size, kind) = vault_source(&job.source, job.name.as_deref(), &job.families)?;
    require_confirmation("vault add", job.yes || job.force)?;
    let request = OpenRequest::read_write(job.options, job.elevation, job.trace_io, None);
    let (mut device, info, plan) = open_vault(&job.target, &request, job.force, deps, progress)?;
    refuse_unknown_family(&*device, &plan, &name, &kind)?;
    let _awake = keep_awake(&info, deps, "Adding a file to a vault");
    let mut file = std::fs::File::open(&job.source).map_err(|e| {
        fail(
            Code::SourceUnreadable,
            format!("{}: {e}", job.source.display()),
        )
    })?;
    announce(Phase::Write, Some(size), deps, progress)?;
    let mut report = guarded(deps, progress);
    log::info!(target: "bonk::write", name = name.as_str(), bytes = size; "vault add starting");
    let image = NewImage {
        name: &name,
        size,
        location: kind.family.location,
        expected_sha256: job.expected_sha256.as_deref(),
    };
    let sha256 = add_and_verify(&mut *device, &plan, &image, &mut file, &mut report)?;
    log::info!(target: "bonk::write", name = name.as_str(); "vault add finished");
    Ok(VaultAddDone {
        schema_version: SCHEMA_VERSION,
        event: "result",
        target: info,
        name,
        size_bytes: size,
        family: kind.family.id,
        family_name: kind.family.name,
        arch: kind.arch,
        sha256,
        verified: true,
    })
}

fn refuse_unknown_family(
    device: &dyn BlockDevice,
    plan: &VaultPlan,
    name: &str,
    kind: &vault::IsoKind,
) -> Result<(), JobError> {
    if vault::vault_families(device, plan)
        .iter()
        .any(|family| family.id == kind.family.id)
    {
        return Ok(());
    }
    Err(fail(
        Code::IsoNotForVault,
        format!(
            "{name}: this vault's menu does not start {} yet: bonk vault update first",
            kind.family.name
        ),
    ))
}

pub(super) struct NewImage<'a> {
    pub(super) name: &'a str,
    pub(super) size: u64,
    pub(super) location: bool,
    pub(super) expected_sha256: Option<&'a str>,
}

pub(super) fn add_and_verify(
    device: &mut dyn BlockDevice,
    plan: &VaultPlan,
    image: &NewImage<'_>,
    file: &mut dyn std::io::Read,
    report: &mut dyn FnMut(&Progress) -> Control,
) -> Result<String, JobError> {
    let &NewImage {
        name,
        size,
        location,
        expected_sha256,
    } = image;
    let mut advance = Advance::start(Phase::Write, size, &mut *report);
    let added = vault::add_image(
        &mut PacedFlush::new(&mut *device),
        plan,
        name,
        size,
        location,
        file,
        &mut |n| advance.add(n),
    );
    let flushed = flush(device);
    let added = added.map_err(edit_error)?;
    flushed?;
    if expected_sha256.is_some_and(|expected| !added.sha256.eq_ignore_ascii_case(expected)) {
        vault::remove_image(device, plan, name).map_err(edit_error)?;
        flush(device)?;
        return Err(changed_image(&format!(
            "SHA-256 {} copied, then taken off the vault",
            added.sha256
        )));
    }
    drop_cache_before_verify(device);
    let mut advance = Advance::start(Phase::Verify, size, &mut *report);
    vault::verify_image(device, plan, &added, location, &mut |n| advance.add(n))
        .map_err(|e| read_back_error(e, name))?;
    Ok(added.sha256)
}

pub fn vault_remove(job: &VaultRemoveJob, deps: &Deps<'_>) -> Result<VaultRemoveDone, JobError> {
    require_confirmation("vault remove", job.yes || job.force)?;
    let request = OpenRequest::read_write(job.options, job.elevation, job.trace_io, None);
    let (mut device, info, plan) = open_vault(&job.target, &request, job.force, deps, &mut |_| {
        Control::Continue
    })?;
    let freed = vault::remove_image(&mut *device, &plan, &job.name).map_err(edit_error)?;
    flush(&mut *device)?;
    log::info!(target: "bonk::write", name = job.name.as_str(); "vault remove finished");
    Ok(VaultRemoveDone {
        schema_version: SCHEMA_VERSION,
        event: "result",
        target: info,
        name: job.name.clone(),
        freed_bytes: freed,
    })
}
