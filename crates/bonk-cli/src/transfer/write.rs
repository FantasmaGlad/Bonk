use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bonk_core::efi::Loader;
use bonk_core::format::table::TableKind;
use bonk_core::route::Way;
use bonk_core::write::{Phase, Progress, VerifyReport};
use bonk_hal::format_size;

use super::args::*;
use super::notify::Notices;
use super::output::*;
use crate::fetch;
use bonk_ops::job::{self, Deps, TraceIo, WriteJob, WriteOutcome};
pub(crate) fn run_write(
    args: &WriteArgs,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    bonk_hal::interrupt::install();
    let (source, expected_sha256, file_name, hybrid) = match &args.image {
        Some(id) => match crate::catalog::image_source(
            id,
            args.catalog_url.as_deref(),
            args.cache_dir.as_deref(),
            crate::catalog::Destination::Drive,
        ) {
            Ok(found) => (found.url, Some(found.sha256), found.file_name, found.hybrid),
            Err(error) => return finish::<()>(Err(error), &args.common, out, err, |_, _| Ok(())),
        },
        None => (
            args.source.clone().unwrap_or_default(),
            args.sha256.clone(),
            args.file_name.clone(),
            false,
        ),
    };
    let mut job = write_job(args, source.clone(), expected_sha256);
    job.mode = crate::catalog::mode_for(job.mode, hybrid);
    log::debug!(target: "bonk::cli", target_kind = if args.common.simulate { "image" } else { "disk" }, dry_run = args.dry_run; "command write");
    let mut notices = Notices::new(args.notify);
    let mut download: Option<Progress> = None;
    let result = {
        let mut shown = sink(
            progress_mode(args.common.progress, quiet),
            &mut *out,
            &mut *err,
        );
        let mut progress = |update: &Progress| {
            if update.phase == Phase::Download {
                download = Some(update.clone());
            }
            notices.progress(update);
            shown(update)
        };
        let request = fetch::Request {
            source: &source,
            sha256_file: args.sha256_file.as_deref(),
            cache_dir: args.cache_dir.as_deref(),
            file_name: file_name.as_deref(),
        };
        fetch::write(&request, &mut job, deps, &mut progress)
    };
    notices.end(&result);
    let no_repair_gpt = args.no_repair_gpt;
    let code = finish(
        result,
        &args.common,
        out,
        err,
        |outcome, out| match outcome {
            WriteOutcome::Plan(plan) => plan_lines(plan, out),
            WriteOutcome::Extracted(done) => extracted_lines(done, out),
            WriteOutcome::Done(done) => done_lines(done, download.as_ref(), no_repair_gpt, out),
        },
    );
    if code == 0 {
        cache_note(args, &source, out);
    }
    code
}

fn write_job(args: &WriteArgs, source: PathBuf, expected_sha256: Option<String>) -> WriteJob {
    WriteJob {
        target: args.common.target(),
        source,
        options: args.common.write_options(),
        verify: !args.no_verify,
        repair_gpt: !args.no_repair_gpt,
        trace_io: args.common.trace_io.map(TraceIo::from),
        dry_run: args.dry_run,
        yes: args.yes,
        expected_sha256,
        mode: args.mode.into(),
        table: args.table.into(),
        elevation: args.common.elevate.into(),
        force: args.force,
    }
}

fn cache_note(args: &WriteArgs, source: &Path, out: &mut dyn Write) {
    let text = !args.common.json && args.common.progress != ProgressMode::Json;
    let downloaded = source.to_str().is_some_and(bonk_catalog::is_url);
    if text
        && downloaded
        && let Some(bytes) = crate::cache::directory(args.cache_dir.as_deref())
            .and_then(|dir| crate::cache::total_bytes(&dir).ok())
    {
        let _ = writeln!(
            out,
            "  Download cache: {} (bonk cache clean to empty it)",
            format_size(bytes, bonk_hal::Lang::En)
        );
    }
}

fn plan_lines(plan: &job::Plan, out: &mut dyn Write) -> io::Result<()> {
    writeln!(out, "Plan (nothing is written):")?;
    writeln!(out, "  Target: {}", target_line(&plan.target))?;
    writeln!(
        out,
        "  Source: {} ({}{})",
        plan.source.path,
        plan.source.format,
        plan.source.size_bytes.map_or_else(String::new, |s| format!(
            ", {}",
            format_size(s, bonk_hal::Lang::En)
        ))
    )?;
    writeln!(out, "  Image: {}", image_line(&plan.image))?;
    if let Some(way) = way_line(plan.route) {
        writeln!(out, "  Route: {way}")?;
    }
    if plan.sha256_checked {
        writeln!(out, "  File hash: matches")?;
    }
    if !plan.unmount.is_empty() {
        writeln!(out, "  Unmount: {}", plan.unmount.join(", "))?;
    }
    if let Some(extraction) = &plan.extraction {
        extraction_lines(extraction, out)?;
    }
    loader_lines(&plan.efi_loaders, out)?;
    writeln!(out, "  Steps: {}", plan.steps.join(", "))
}

fn extracted_lines(done: &job::ExtractDone, out: &mut dyn Write) -> io::Result<()> {
    writeln!(
        out,
        "Windows drive written: {} in {} ({}/s)",
        format_size(done.write.bytes, bonk_hal::Lang::En),
        seconds(done.write.elapsed_ms),
        format_size(done.write.bytes_per_second as u64, bonk_hal::Lang::En)
    )?;
    writeln!(out, "  Target: {}", target_line(&done.target))?;
    extraction_lines(&done.extraction, out)?;
    writeln!(
        out,
        "  Verification: passed ({} files read back, {} bytes)",
        done.verify.files, done.verify.bytes
    )?;
    if !done.verify.cache_dropped {
        writeln!(
            out,
            "  Warning: the system cache could not be dropped, the read-back may have read memory and not the drive"
        )?;
    }
    Ok(())
}

fn done_lines(
    done: &job::WriteDone,
    download: Option<&Progress>,
    no_repair_gpt: bool,
    out: &mut dyn Write,
) -> io::Result<()> {
    writeln!(
        out,
        "Write finished: {}",
        speed(
            done.write.bytes,
            done.write.elapsed_ms,
            done.write.bytes_per_second
        )
    )?;
    writeln!(out, "  Target: {}", target_line(&done.target))?;
    writeln!(
        out,
        "  Source: {} ({})",
        done.source.path, done.source.format
    )?;
    if let Some(d) = download {
        writeln!(
            out,
            "  Download: {} via {}",
            speed(d.bytes_done, d.elapsed_ms, d.bytes_per_second),
            bonk_net::route_shown()
        )?;
    }
    writeln!(out, "  Image: {}", image_line(&done.image))?;
    loader_lines(&done.efi_loaders, out)?;
    if done.sha256_checked {
        writeln!(out, "  File hash: matches")?;
    }
    if !done.unmounted.is_empty() {
        writeln!(out, "  Unmounted: {}", done.unmounted.join(", "))?;
    }
    writeln!(out, "  SHA-256: {}", done.write.sha256)?;
    match &done.verify {
        Some(v) => {
            writeln!(
                out,
                "  Verification: passed, read back {}",
                speed(v.bytes, v.elapsed_ms, v.bytes_per_second)
            )?;
            cache_warning(v, out)?;
        }
        None => writeln!(out, "  Verification: not requested")?,
    }
    if done.hybrid_mbr {
        writeln!(
            out,
            "  Hybrid MBR: EFI partition on the ISO's boot image, read back"
        )?;
    }
    match &done.gpt_repair {
        Some(r) => writeln!(out, "  GPT: repaired ({})", r.actions.join(", ")),
        None if no_repair_gpt => writeln!(out, "  GPT: check not requested"),
        None if !bonk_core::repair::repairs(&done.image) => {
            writeln!(out, "  GPT: kept as published, as an ISO")
        }
        None => writeln!(out, "  GPT: nothing to repair"),
    }
}

pub(super) fn extraction_lines(
    extraction: &job::Extraction,
    out: &mut dyn Write,
) -> io::Result<()> {
    writeln!(
        out,
        "  Mode: extraction, {} files, FAT32 on {}, UEFI boot on {}",
        extraction.files,
        extraction.table.name(),
        extraction
            .architectures
            .iter()
            .map(|machine| machine.name())
            .collect::<Vec<_>>()
            .join(", ")
    )?;
    let bios = if extraction.firmware.contains(&job::Firmware::Bios) {
        "yes, boot code written by Bonk"
    } else if extraction.table == TableKind::Gpt {
        "no, GPT table (--table mbr adds it)"
    } else {
        "no, the image has no bootmgr for x86 or the drive has sectors other than 512 bytes"
    };
    writeln!(out, "  BIOS boot: {bios}")?;
    if extraction.wim_parts > 0 {
        writeln!(
            out,
            "  install.wim split into {} .swm parts, without recompression",
            extraction.wim_parts
        )?;
    }
    writeln!(out, "  Secure Boot: {}", extraction.secure_boot)
}

pub(super) fn way_line(way: Way) -> Option<&'static str> {
    match way {
        Way::Raw => Some("written as is"),
        Way::Hybrid => {
            Some("written as published, then an MBR naming its EFI image: starts in UEFI only")
        }
        Way::Extract => None,
    }
}

pub(super) fn loader_lines(loaders: &[Loader], out: &mut dyn Write) -> io::Result<()> {
    for loader in loaders {
        writeln!(
            out,
            "  Secure Boot ({}): {}",
            loader.machine.name(),
            loader.signer.meaning()
        )?;
    }
    Ok(())
}

fn speed(bytes: u64, elapsed_ms: u64, per_second: f64) -> String {
    format!(
        "{} in {} ({}/s)",
        format_size(bytes, bonk_hal::Lang::En),
        seconds(elapsed_ms),
        format_size(per_second as u64, bonk_hal::Lang::En)
    )
}

pub(super) fn cache_warning(report: &VerifyReport, out: &mut dyn Write) -> io::Result<()> {
    if report.cache_dropped {
        return Ok(());
    }
    writeln!(
        out,
        "  Warning: the system cache could not be dropped, the read-back may have read memory and not the drive"
    )
}
