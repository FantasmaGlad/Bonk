use std::path::PathBuf;

use bonk_core::analysis::ImageReport;
use bonk_core::codec::{Format, Source};
use bonk_core::efi;
use bonk_core::format::table::TableKind;
use bonk_core::hybrid::{MBR_LEN, hybrid_mbr};
use bonk_core::route::{self, Route};
use bonk_core::write::{Control, Progress};
use bonk_hal::{Elevation, FilterOptions};

use super::extract;
use super::source::ImageFile;
use super::target::{Chosen, choose, keep_awake};
use super::types::{Deps, JobError, SourceInfo, Target, TraceIo, WriteMode, WriteOutcome, fail};
use crate::errors::Code;

mod checks;
mod plan;
mod raw;
#[cfg(test)]
mod tests;
mod windows;

pub(in crate::job) use checks::*;
pub(in crate::job) use plan::*;
pub(in crate::job) use raw::*;
pub(in crate::job) use windows::*;

pub struct WriteJob {
    pub target: Target,
    pub source: PathBuf,
    /// The image inside a zip archive that holds several files.
    pub entry: Option<String>,
    pub options: FilterOptions,
    pub verify: bool,
    pub repair_gpt: bool,
    pub trace_io: Option<TraceIo>,
    pub dry_run: bool,
    pub yes: bool,
    pub expected_sha256: Option<String>,
    pub mode: WriteMode,
    /// Windows drive table; no effect on a raw write, whose table comes from the image.
    pub table: TableKind,
    pub elevation: Elevation,
    /// Implies `yes` and allows an internal disk the filter options already admit.
    pub force: bool,
}

/// # Errors
/// `InvalidArgument` unless 64 hexadecimal characters.
pub fn normalize_sha256(text: &str) -> Result<String, JobError> {
    let hex = text.trim().to_ascii_lowercase();
    if bonk_core::write::is_sha256(&hex) {
        Ok(hex)
    } else {
        Err(fail(
            Code::InvalidArgument,
            format!("invalid SHA-256 hash: '{hex}' (64 hexadecimal characters)"),
        ))
    }
}

/// What would refuse the write whatever the image: checked before a long download, which must not end on a
/// refusal already known. Touches nothing.
///
/// # Errors
/// Target refused, or confirmation missing.
pub fn precheck(job: &WriteJob, deps: &Deps<'_>) -> Result<(), JobError> {
    let chosen = choose(&job.target, job.options, deps)?;
    if job.dry_run {
        return Ok(());
    }
    confirm(job, &chosen)
}

pub fn write(
    job: &WriteJob,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<WriteOutcome, JobError> {
    refuse_source_as_target(job)?;
    let file = ImageFile::open(&job.source)?.entry(job.entry.clone());
    let chosen = choose(&job.target, job.options, deps)?;
    // Before any parsing: a file that is not the published one is not read further.
    if let Some(expected) = &job.expected_sha256 {
        check_sha256(&file, &job.source, expected, deps, progress)?;
    }
    let (source, source_info) = file.decoded()?;
    let (image, head) = analyze_source(&file, &job.source, source_info.size_bytes)?;
    let planned = route_of(&file, &source_info, &image, &head, job.mode)?;
    let way = planned.way();
    let hybrid_mbr = match planned {
        Route::Extract(windows) => {
            return write_windows(
                &windows,
                &file,
                source_info,
                image,
                chosen,
                job,
                deps,
                progress,
            );
        }
        Route::Hybrid(mbr) => Some(mbr),
        Route::Raw => None,
    };
    let efi_loaders = if source_info.format == Format::Raw {
        efi::loaders(&file, &head)
    } else {
        efi::loaders(head.as_slice(), &head)
    };
    refuse_if_too_large(
        needed_bytes(&source_info, &image, job.mode),
        chosen.info.size_bytes,
    )?;

    let sha256_checked = job.expected_sha256.is_some();

    if job.dry_run {
        let steps = planned_steps(job, &chosen, &image);
        return Ok(plan(
            chosen,
            source_info,
            image,
            sha256_checked,
            steps,
            Boot {
                route: way,
                extraction: None,
                efi_loaders,
            },
        ));
    }
    confirm(job, &chosen)?;
    let checked = Checked {
        source_info,
        image,
        sha256_checked,
        hybrid_mbr,
        efi_loaders,
    };
    rehearse_then_write(job, chosen, &file, source, checked, deps, progress)
}

fn rehearse_then_write(
    job: &WriteJob,
    chosen: Chosen,
    file: &ImageFile,
    source: Source,
    checked: Checked,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<WriteOutcome, JobError> {
    let _awake = keep_awake(&chosen.info, deps, "Writing an image to a drive");
    if !checked.sha256_checked && checked.source_info.format != Format::Raw {
        rehearse(
            file,
            &checked.image,
            chosen.info.size_bytes,
            job.mode,
            deps,
            progress,
        )?;
    }
    write_raw(job, chosen, source, checked, deps, progress)
}

pub(in crate::job) struct Checked {
    pub(in crate::job) source_info: SourceInfo,
    pub(in crate::job) image: ImageReport,
    pub(in crate::job) sha256_checked: bool,
    pub(in crate::job) hybrid_mbr: Option<[u8; MBR_LEN]>,
    pub(in crate::job) efi_loaders: Vec<efi::Loader>,
}

fn route_of(
    file: &ImageFile,
    source_info: &SourceInfo,
    image: &ImageReport,
    head: &[u8],
    mode: WriteMode,
) -> Result<Route<extract::WindowsImage, [u8; MBR_LEN]>, JobError> {
    let compressed = source_info.format != Format::Raw;
    let windows = if route::looks_for_windows(image, mode, compressed) {
        extract::detect(file)?
    } else {
        None
    };
    let planned = route::plan(image, mode, compressed, windows, || {
        if compressed {
            hybrid_mbr(head)
        } else {
            hybrid_mbr(file)
        }
    })
    .map_err(refused)?;
    if let Some(problem) = &planned.overridden {
        log::warn!(target: "bonk::write", code = refusal_code(problem).id(), reason = problem.to_string().as_str(); "written anyway: raw mode");
    }
    Ok(planned.route)
}
