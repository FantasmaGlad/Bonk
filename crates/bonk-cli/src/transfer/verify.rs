use std::io::Write;
use std::path::Path;

use bonk_hal::format_size;

use super::args::*;
use super::lines::cache_warning;
use super::output::*;
use crate::config::ViewDefaults;
use crate::notices::Opener;
use bonk_hal::notify::Step;
use bonk_ops::errors::Code;
use bonk_ops::job::{
    self, Deps, DiscReference, DiscVerifyDone, DiscVerifyJob, JobError, Optical, TraceIo, VerifyJob,
};

use crate::catalog;
use crate::startup::Env;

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
    let Some(source) = args.source.clone() else {
        let refused = JobError {
            code: Code::InvalidArgument,
            message: "--image compares the disc in an optical drive: give the image file to compare a disk".to_owned(),
        };
        return finish::<job::VerifyDone>(Err(refused), &args.common, out, err, verify_lines);
    };
    let job = VerifyJob {
        target: args.common.target(),
        source,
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
    env: &Env,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    bonk_hal::interrupt::install();
    let given = DiscSource {
        source: args.source.as_deref(),
        entry: args.entry.as_deref(),
        image: args.image.as_deref(),
        catalog_url: args.catalog_url.as_deref(),
        cache_dir: args.cache_dir.as_deref(),
    };
    let job = match disc_reference(&given, &env.catalog) {
        Ok(reference) => DiscVerifyJob {
            drive: args.common.target.clone(),
            reference,
        },
        Err(refused) => return finish(Err(refused), &args.common, out, err, disc_lines),
    };
    let result = {
        let mut shown = sink(
            progress_mode(args.common.progress, quiet),
            &mut *out,
            &mut *err,
        );
        env.notices.open(args.notify).watch(
            &mut shown,
            |progress| job::verify_disc(&job, &env.optical, deps, progress),
            |_| Some(Step::Verified),
        )
    };
    finish(result, &args.common, out, err, disc_lines)
}

pub(crate) struct DiscSource<'a> {
    pub(crate) source: Option<&'a Path>,
    pub(crate) entry: Option<&'a str>,
    pub(crate) image: Option<&'a str>,
    pub(crate) catalog_url: Option<&'a str>,
    pub(crate) cache_dir: Option<&'a Path>,
}

pub(crate) fn disc_reference(
    given: &DiscSource<'_>,
    access: &catalog::Access,
) -> Result<DiscReference, JobError> {
    let Some(id) = given.image else {
        return Ok(DiscReference::File {
            path: given.source.map(Path::to_path_buf).unwrap_or_default(),
            entry: given.entry.map(str::to_owned),
        });
    };
    let (loaded, _, _) = catalog::load_from(access, given.catalog_url, given.cache_dir)?;
    let found = catalog::resolve_image(&loaded.catalog, id, catalog::Destination::Disc)?;
    if !found.disc_image {
        return Err(JobError {
            code: Code::InvalidArgument,
            message: format!(
                "'{id}' is not published as an ISO image: its signed hash is not that of the disc; download it, then give the file"
            ),
        });
    }
    Ok(DiscReference::Signed {
        image: id.to_owned(),
        size_bytes: found.size_bytes,
        sha256: found.sha256,
    })
}

pub(crate) fn schema_verify_disc() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(DiscVerifyDone)).unwrap_or_default()
}

fn disc_lines(done: &DiscVerifyDone, out: &mut dyn Write) -> std::io::Result<()> {
    let reference = done.catalog_image.as_ref().map_or_else(
        || "the image".to_owned(),
        |id| format!("the signed hash of {id}"),
    );
    writeln!(
        out,
        "Verification passed: {} identical to {reference} (disc in drive {} ({}))",
        format_size(done.image_bytes, bonk_hal::Lang::En),
        done.drive.id,
        done.drive.path
    )?;
    writeln!(out, "  SHA-256: {}", done.sha256)
}
