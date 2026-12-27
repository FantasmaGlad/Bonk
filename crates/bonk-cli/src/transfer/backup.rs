// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::Write;

use bonk_hal::format_size;
use bonk_ops::job::{self, BackupJob, Deps, DiscBackupDone, DiscBackupJob, Optical, TraceIo};

use super::args::*;
use super::output::*;
use crate::config::ViewDefaults;
use crate::notices::Opener;
use crate::startup::Env;
use bonk_hal::notify::Step;

pub(crate) fn run_backup(
    args: &BackupArgs,
    view: &ViewDefaults,
    notices: &Opener,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    bonk_hal::interrupt::install();
    let job = BackupJob {
        target: args.common.target(),
        destination: args.file.clone(),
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
            |progress| job::backup(&job, deps, progress),
            |done| {
                Some(Step::Saved {
                    path: done.destination.clone(),
                })
            },
        )
    };
    finish(result, &args.common, out, err, backup_lines)
}

fn backup_lines(done: &job::BackupDone, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(
        out,
        "Backup done: {} read from {} into {}, read back and identical",
        format_size(done.read.bytes, bonk_hal::Lang::En),
        target_line(&done.target),
        done.destination
    )?;
    if !done.read.cache_dropped {
        writeln!(
            out,
            "  Warning: the system cache could not be dropped, the read may have returned memory and not the drive"
        )?;
    }
    writeln!(out, "  SHA-256: {}", done.read.sha256)?;
    if done.mounted.is_empty() {
        return Ok(());
    }
    writeln!(
        out,
        "  Mounted during the read: {}. If a file changed meanwhile the image is inconsistent: unmount the drive and back it up again to be sure.",
        done.mounted.join(", ")
    )
}

pub(crate) fn schema_backup() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(job::BackupDone)).unwrap_or_default()
}

pub(crate) fn backs_up_a_disc(args: &BackupArgs, optical: &Optical) -> bool {
    !args.common.simulate && job::is_optical_drive(&args.common.target, optical)
}

pub(crate) fn run_backup_disc(
    args: &BackupArgs,
    env: &Env,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    bonk_hal::interrupt::install();
    let job = DiscBackupJob {
        drive: args.common.target.clone(),
        destination: args.file.clone(),
    };
    let result = {
        let mut shown = sink(
            progress_mode(args.common.progress, quiet),
            &mut *out,
            &mut *err,
        );
        env.notices.open(args.notify).watch(
            &mut shown,
            |progress| job::backup_disc(&job, &env.optical, deps, progress),
            |done| {
                Some(Step::Saved {
                    path: done.destination.clone(),
                })
            },
        )
    };
    finish(result, &args.common, out, err, disc_backup_lines)
}

fn disc_backup_lines(done: &DiscBackupDone, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(
        out,
        "Backup done: {} read from the disc in drive {} ({}) into {}, read back and identical",
        format_size(done.read.bytes, bonk_hal::Lang::En),
        done.drive.id,
        done.drive.path,
        done.destination
    )?;
    writeln!(out, "  SHA-256: {}", done.read.sha256)
}

pub(crate) fn schema_backup_disc() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(DiscBackupDone)).unwrap_or_default()
}
