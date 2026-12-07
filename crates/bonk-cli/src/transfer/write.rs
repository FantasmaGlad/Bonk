use std::io::Write;
use std::path::{Path, PathBuf};

use bonk_core::write::{Phase, Progress};
use bonk_hal::format_size;
use bonk_ops::job::{Deps, TraceIo, WriteJob, WriteOutcome};

use super::args::*;
use super::lines::{done_lines, extracted_lines, plan_lines};
use super::output::*;
use crate::fetch;
use crate::notices::Opener;
use bonk_hal::notify::Step;

pub(crate) fn run_write(
    args: &WriteArgs,
    opener: &Opener,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    bonk_hal::interrupt::install();
    let (source, expected_sha256, file_name, size_bytes, hybrid) = match &args.image {
        Some(id) => match crate::catalog::image_source(
            id,
            args.catalog_url.as_deref(),
            args.cache_dir.as_deref(),
            crate::catalog::Destination::Drive,
        ) {
            Ok(found) => (
                found.url,
                Some(found.sha256),
                found.file_name,
                Some(found.size_bytes),
                found.hybrid,
            ),
            Err(error) => return finish::<()>(Err(error), &args.common, out, err, |_, _| Ok(())),
        },
        None => (
            args.source.clone().unwrap_or_default(),
            args.sha256.clone(),
            args.file_name.clone(),
            None,
            false,
        ),
    };
    let mut job = write_job(args, source.clone(), expected_sha256);
    job.mode = crate::catalog::mode_for(job.mode, hybrid);
    log::debug!(target: "bonk::cli", target_kind = if args.common.simulate { "image" } else { "disk" }, dry_run = args.dry_run; "command write");
    let mut notices = opener.open(args.notify);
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
            size_bytes,
        };
        fetch::write(&request, &mut job, deps, &mut progress)
    };
    notices.end(&result, written);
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

fn written(outcome: &WriteOutcome) -> Option<Step> {
    match outcome {
        WriteOutcome::Plan(_) => None,
        WriteOutcome::Done(done) => Some(Step::Written {
            verified: done.verify.is_some(),
        }),
        // A Windows drive is always read back file by file.
        WriteOutcome::Extracted(_) => Some(Step::Written { verified: true }),
    }
}

fn write_job(args: &WriteArgs, source: PathBuf, expected_sha256: Option<String>) -> WriteJob {
    WriteJob {
        target: args.common.target(),
        source,
        entry: args.entry.clone(),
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
