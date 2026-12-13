use std::io::Write;

use bonk_hal::format_size;

use super::args::*;
use super::lines::cache_warning;
use super::output::*;
use crate::config::ViewDefaults;
use crate::notices::Opener;
use bonk_hal::notify::Step;
use bonk_ops::job::{self, Deps, DiscVerifyDone, DiscVerifyJob, Optical, TraceIo, VerifyJob};

pub(crate) fn run_verify(
    args: &VerifyArgs,
    view: &ViewDefaults,
    notices: &Opener,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    bonk_hal::interrupt::install();
    let job = VerifyJob {
        target: args.common.target(),
        source: args.source.clone(),
        entry: args.entry.clone(),
        options: args.common.options(view),
        trace_io: args.common.trace_io.map(TraceIo::from),
        elevation: args.common.elevate.into(),
    };
    let result = {
        let mut shown = sink(
            progress_mode(args.common.progress, quiet),
            &mut *out,
            &mut *err,
        );
        notices.open(args.notify).watch(
            &mut shown,
            |progress| job::verify(&job, deps, progress),
            |_| Some(Step::Verified),
        )
    };
    finish(result, &args.common, out, err, verify_lines)
}

fn verify_lines(done: &job::VerifyDone, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(
        out,
        "Verification passed: {} identical to the image ({})",
        format_size(done.verify.bytes, bonk_hal::Lang::En),
        target_line(&done.target)
    )?;
    if done.ignored_ranges.is_empty() {
        cache_warning(done.verify.cache_dropped, out)?;
        return writeln!(out, "  SHA-256: {}", done.verify.sha256);
    }
    let excluded: u64 = done.ignored_ranges.iter().map(|r| r.length).sum();
    writeln!(
        out,
        "  Excluded from the comparison: {excluded} bytes of GPT fields its repair rewrites"
    )?;
    cache_warning(done.verify.cache_dropped, out)?;
    // Repaired bytes are zeroed on both sides, so this hash never matches the publisher's.
    writeln!(
        out,
        "  SHA-256 of the compared content, excluded bytes zeroed (it differs from the image's own hash): {}",
        done.verify.sha256
    )
}

pub(crate) fn verifies_a_disc(args: &VerifyArgs, optical: &Optical) -> bool {
    !args.common.simulate && job::is_optical_drive(&args.common.target, optical)
}

pub(crate) fn run_verify_disc(
    args: &VerifyArgs,
    optical: &Optical,
    notices: &Opener,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    bonk_hal::interrupt::install();
    let job = DiscVerifyJob {
        drive: args.common.target.clone(),
        source: args.source.clone(),
        entry: args.entry.clone(),
    };
    let result = {
        let mut shown = sink(
            progress_mode(args.common.progress, quiet),
            &mut *out,
            &mut *err,
        );
        notices.open(args.notify).watch(
            &mut shown,
            |progress| job::verify_disc(&job, optical, deps, progress),
            |_| Some(Step::Verified),
        )
    };
    finish(result, &args.common, out, err, disc_lines)
}

pub(crate) fn schema_verify_disc() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(DiscVerifyDone)).unwrap_or_default()
}

fn disc_lines(done: &DiscVerifyDone, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(
        out,
        "Verification passed: {} identical to the image (disc in drive {} ({}))",
        format_size(done.image_bytes, bonk_hal::Lang::En),
        done.drive.id,
        done.drive.path
    )?;
    writeln!(out, "  SHA-256: {}", done.sha256)
}
