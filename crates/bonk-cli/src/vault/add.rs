// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::Write;

use bonk_hal::format_size;
use std::path::PathBuf;

use bonk_core::write::{Control, Progress};
use bonk_ops::errors::Code;
use bonk_ops::job::{self, Deps, JobError, TraceIo, VaultAddDone, VaultAddJob};

use super::AddArgs;
use crate::catalog::{self, Destination, download};
use crate::startup::Env;
use crate::transfer::{finish, progress_mode, sink, target_line};
use crate::vault::arch_name;
use bonk_hal::notify::Step;

pub(super) fn run_add(
    args: &AddArgs,
    env: &Env,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let result = {
        let mut shown = sink(
            progress_mode(args.common.progress, quiet),
            &mut *out,
            &mut *err,
        );
        env.notices.open(args.notify).watch(
            &mut shown,
            |progress| add(args, &env.catalog, deps, progress),
            |done| {
                Some(Step::VaultAdded {
                    name: done.name.clone(),
                })
            },
        )
    };
    finish(result, &args.common, out, err, |done, out| {
        writeln!(
            out,
            "Added to the vault on {}: {}",
            target_line(&done.target),
            done.name
        )?;
        writeln!(
            out,
            "  {}, {}, {}",
            format_size(done.size_bytes, bonk_hal::Lang::En),
            done.family_name,
            arch_name(done.arch)
        )?;
        writeln!(out, "  sha256 {}", done.sha256)?;
        if done.verified {
            writeln!(out, "  Read-back: matches")?;
        }
        Ok(())
    })
}

fn add(
    args: &AddArgs,
    access: &catalog::Access,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<VaultAddDone, JobError> {
    let (source, expected_sha256) = source(args, access, deps, progress)?;
    let job = VaultAddJob {
        target: args.common.target(),
        source,
        expected_sha256,
        name: None,
        options: args.common.write_options(),
        trace_io: args.common.trace_io.map(TraceIo::from),
        yes: args.yes,
        force: args.internal.force,
        elevation: args.common.elevate.into(),
        families: families(args, access)?,
    };
    job::vault_add(&job, deps, progress)
}

fn families(
    args: &AddArgs,
    access: &catalog::Access,
) -> Result<Vec<bonk_core::vault::VaultFamily>, JobError> {
    match &args.families {
        Some(file) => catalog::families_file(file),
        None => Ok(catalog::saved_families(access, args.cache_dir.as_deref())),
    }
}

fn source(
    args: &AddArgs,
    access: &catalog::Access,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(PathBuf, Option<String>), JobError> {
    let Some(id) = &args.image else {
        return Ok((args.iso.clone().unwrap_or_default(), None));
    };
    if !args.yes && !args.internal.force {
        return Err(JobError {
            code: Code::ConfirmationRequired,
            message: "nothing downloaded or written without --yes or --force".to_owned(),
        });
    }
    let request = download::Request {
        id,
        catalog_url: args.catalog_url.as_deref(),
        cache_dir: args.cache_dir.as_deref(),
        destination: Destination::Vault,
    };
    let kept = download::fetch_checked(&request, access, deps, progress)?;
    Ok((PathBuf::from(kept.path), Some(kept.sha256)))
}
