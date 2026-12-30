// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::Write;

use bonk_core::format::Filesystem;
use bonk_core::format::table::TableKind;
use bonk_hal::format_size;
use clap::{Args, ValueEnum};

use crate::transfer::{CommonArgs, finish, target_line};
use bonk_ops::job::{self, Deps, FormatDone, FormatJob, TraceIo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum FsArg {
    Fat32,
    Exfat,
    Ntfs,
    Ext4,
}

impl From<FsArg> for Filesystem {
    fn from(arg: FsArg) -> Self {
        match arg {
            FsArg::Fat32 => Self::Fat32,
            FsArg::Exfat => Self::Exfat,
            FsArg::Ntfs => Self::Ntfs,
            FsArg::Ext4 => Self::Ext4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum TableArg {
    Gpt,
    Mbr,
}

impl From<TableKind> for TableArg {
    fn from(kind: TableKind) -> Self {
        match kind {
            TableKind::Gpt => Self::Gpt,
            TableKind::Mbr => Self::Mbr,
        }
    }
}

impl From<TableArg> for TableKind {
    fn from(arg: TableArg) -> Self {
        match arg {
            TableArg::Gpt => Self::Gpt,
            TableArg::Mbr => Self::Mbr,
        }
    }
}

/// Return a disk to storage use: one table, one partition, one filesystem. Erases everything
#[derive(Debug, Args)]
#[command(long_about = None)]
pub(crate) struct FormatArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Filesystem; by default fat32 up to 32 GiB, exfat above
    #[arg(long, value_enum)]
    fs: Option<FsArg>,

    /// Partition table
    #[arg(long, value_enum, default_value_t = TableKind::FORMAT_DEFAULT.into())]
    table: TableArg,

    /// Volume label
    #[arg(long, value_name = "NAME")]
    label: Option<String>,

    /// Confirm the format: without --yes or --force, Bonk does nothing
    #[arg(long)]
    yes: bool,

    /// Describe what would be done without writing anything
    #[arg(long)]
    dry_run: bool,

    /// Confirm like --yes, and allow an internal disk admitted by --show-internal, without a question.
    /// Never a system disk: the safety filter stays in charge
    #[arg(long)]
    force: bool,
}

impl FormatArgs {
    pub(crate) fn touches_real_disk(&self) -> bool {
        !self.common.simulate && !self.dry_run
    }
}

pub(crate) fn schema_format() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(FormatDone)).unwrap_or_default()
}

pub(crate) fn run_format(
    args: &FormatArgs,
    deps: &Deps<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    bonk_hal::interrupt::install();
    let job = FormatJob {
        target: args.common.target(),
        filesystem: args.fs.map(Filesystem::from),
        table: args.table.into(),
        label: args.label.clone(),
        options: args.common.write_options(),
        trace_io: args.common.trace_io.map(TraceIo::from),
        dry_run: args.dry_run,
        yes: args.yes,
        force: args.force,
        elevation: args.common.elevate.into(),
    };
    let result = job::format(&job, deps);
    finish(result, &args.common, out, err, format_lines)
}

fn format_lines(done: &FormatDone, out: &mut dyn Write) -> std::io::Result<()> {
    let head = if done.dry_run {
        "Plan (nothing is written):"
    } else {
        "Format finished:"
    };
    let size = done
        .target
        .size_bytes
        .map_or_else(String::new, |s| format_size(s, bonk_hal::Lang::En));
    writeln!(out, "{head} {}: {size}", target_line(&done.target))?;
    let defaulted = if done.filesystem_defaulted {
        " (default)"
    } else {
        ""
    };
    writeln!(
        out,
        "  Table: {}, filesystem: {}{defaulted}",
        done.table.name(),
        done.filesystem
    )?;
    if done.file_size_limit_bytes.is_some() {
        writeln!(
            out,
            "  Limit: a file of 4 GiB or more does not fit; to store one, --fs exfat"
        )?;
    }
    if let Some(label) = &done.label {
        writeln!(out, "  Label: {label}")?;
    }
    if !done.unmounted.is_empty() {
        writeln!(out, "  Unmount: {}", done.unmounted.join(", "))?;
    }
    if done.verified {
        writeln!(out, "  Read-back: matches")?;
    } else if !done.dry_run {
        writeln!(
            out,
            "  Read-back: the table matches; the system wrote the file system"
        )?;
    }
    Ok(())
}
