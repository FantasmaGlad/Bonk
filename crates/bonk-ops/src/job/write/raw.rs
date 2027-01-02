// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use bonk_core::BlockDevice;
use bonk_core::codec::{Format, Source};
use bonk_core::repair::{RepairReport, needs_repair_after_write, repair_gpt};
use bonk_core::write::{self as engine, Control, DEFAULT_CHUNK, Phase, Progress};

use crate::errors::Code;
use crate::job::advance::reading_back;
use crate::job::repair::{inspected, refuse_unkept_repair};
use crate::job::source::ImageFile;
use crate::job::target::{Chosen, OpenRequest, open_target, reread_table};
use crate::job::translate::{guarded, map_verify_error, map_write_error};
use crate::job::types::{Deps, JobError, SCHEMA_VERSION, Target, WriteDone, WriteOutcome, fail};
use crate::job::verify::{drop_cache_before_verify, locate_mismatch, warn_if_cache_kept};

use super::amended::Amended;
use super::*;

pub fn announce(
    phase: Phase,
    total: Option<u64>,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(), JobError> {
    if guarded(deps, progress)(&Progress::begun(phase, total)) == Control::Cancel {
        let before = match phase {
            Phase::Download => "the download",
            Phase::Authorize => "opening the disk",
            _ => "writing to the disk",
        };
        return Err(fail(Code::Cancelled, format!("cancelled before {before}")));
    }
    Ok(())
}

pub(in crate::job) fn write_raw(
    job: &WriteJob,
    chosen: Chosen,
    mut source: Source,
    checked: Checked,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<WriteOutcome, JobError> {
    let Checked {
        content,
        source_info,
        image,
        sha256_checked,
        repairable,
        hybrid_mbr,
        efi_loaders,
    } = checked;
    log::info!(
        target: "bonk::write",
        target_kind = chosen.info.kind.name(), target_path = chosen.info.path.as_str(),
        source = source_info.path.as_str(), format = source_info.format.name();
        "write starting"
    );
    if chosen.disk().is_some() {
        announce(Phase::Authorize, source_info.size_bytes, deps, progress)?;
    }
    let request = OpenRequest::read_write(
        job.options,
        job.elevation,
        job.trace_io,
        source_info.size_bytes,
    );
    let (mut device, info, unmounted) = open_target(chosen, &request, deps)?;
    let write = engine::write_image(
        &mut source.reader,
        &mut *device,
        source_info.size_bytes,
        DEFAULT_CHUNK,
        &mut guarded(deps, progress),
    )
    .map_err(|e| map_write_error(e, source_info.format))?;
    log::info!(target: "bonk::write", bytes = write.bytes, millis = write.elapsed_ms; "write finished");
    refuse_changed_image(&write, &content)?;
    check_complete(&image, write.bytes, job.mode)?;
    let mut amended = Amended::new(&mut *device);
    if let Some(mbr) = &hybrid_mbr {
        write_hybrid_mbr(&mut amended, mbr)?;
    }
    let gpt_repair = (job.repair_gpt && repairable).then(|| repair_if_needed(&mut amended));
    let verify = verify_written(
        amended.read_as_the_image(),
        &write,
        job,
        source_info.format,
        deps,
        progress,
    );
    let gpt_repair = gpt_repair.transpose()?.flatten();
    let verify = verify?;
    drop(device);
    if matches!(job.target, Target::Disk(_)) {
        reread_table(Path::new(&info.path), job.elevation, deps);
    }
    Ok(WriteOutcome::Done(Box::new(WriteDone {
        schema_version: SCHEMA_VERSION,
        event: "result",
        target: info,
        source: source_info,
        image,
        sha256_checked,
        unmounted,
        write,
        verify,
        gpt_repair,
        hybrid_mbr: hybrid_mbr.is_some(),
        efi_loaders,
    })))
}

fn write_hybrid_mbr(device: &mut dyn BlockDevice, mbr: &[u8]) -> Result<(), JobError> {
    let failed =
        |e: bonk_core::block::BlockError| fail(Code::WriteFailed, format!("hybrid MBR: {e}"));
    let mut block = vec![0u8; device.block_size() as usize];
    device.read_at(0, &mut block).map_err(failed)?;
    block[..mbr.len()].copy_from_slice(mbr);
    device.write_at(0, &block).map_err(failed)?;
    device.flush().map_err(failed)?;
    drop_cache_before_verify(device);
    let mut back = vec![0u8; mbr.len()];
    device.read_at(0, &mut back).map_err(failed)?;
    if back != mbr {
        return Err(fail(
            Code::VerifyMismatch,
            "the hybrid MBR did not read back as written",
        ));
    }
    log::info!(target: "bonk::write", "hybrid mbr written and read back");
    Ok(())
}

pub(in crate::job) fn verify_written(
    device: &mut dyn BlockDevice,
    write: &engine::WriteReport,
    job: &WriteJob,
    format: Format,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<Option<engine::VerifyReport>, JobError> {
    if !job.verify {
        return Ok(None);
    }
    reading_back(write.bytes, progress);
    let progress = &mut guarded(deps, progress);
    let report = engine::verify(device, write.bytes, &write.sha256, DEFAULT_CHUNK, progress)
        .map_err(|e| match ImageFile::open(&job.source) {
            Ok(image) => locate_mismatch(
                e,
                &image.entry(job.entry.clone()),
                device,
                write.bytes,
                &[],
                format,
                progress,
            ),
            Err(_) => map_verify_error(e, format),
        })?;
    log::info!(target: "bonk::write", bytes = report.bytes; "verification passed");
    warn_if_cache_kept(&report);
    Ok(Some(report))
}

pub(in crate::job) fn repair_if_needed(
    device: &mut dyn BlockDevice,
) -> Result<Option<RepairReport>, JobError> {
    let layout = inspected(device)?;
    if !needs_repair_after_write(&layout) {
        return Ok(None);
    }
    let report = repair_gpt(device).map_err(|e| fail(Code::GptRepairFailed, e))?;
    device.flush().map_err(|e| fail(Code::GptRepairFailed, e))?;
    drop_cache_before_verify(device);
    refuse_unkept_repair(&inspected(device)?)?;
    log::info!(target: "bonk::write", actions = report.actions.join(",").as_str(); "gpt repaired and read back");
    Ok(Some(report))
}
