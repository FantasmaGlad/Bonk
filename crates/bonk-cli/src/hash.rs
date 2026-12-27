// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use bonk_core::digest::{self, Sums};
use bonk_hal::format_size;
use clap::Args;
use schemars::JsonSchema;
use serde::Serialize;

use crate::errors::{Code, report};

const JSON_SCHEMA_VERSION: u32 = 1;

/// Hashes of an image file, to compare with those its publisher lists
#[derive(Debug, Args)]
// Without it clap would reuse the doc comment above as long help.
#[command(long_about = None)]
pub(crate) struct HashArgs {
    /// Image file, hashed as it is stored: a compressed image gives the hashes of its archive
    file: PathBuf,

    /// JSON output, for scripts
    #[arg(long)]
    json: bool,
}

#[derive(Serialize, JsonSchema)]
struct Report {
    schema_version: u32,
    path: String,
    #[serde(flatten)]
    sums: Sums,
}

pub(crate) fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Report)).unwrap_or_default()
}

pub(crate) fn run_hash(args: &HashArgs, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let sums = match File::open(&args.file).and_then(digest::sums) {
        Ok(sums) => sums,
        Err(error) => {
            return report(
                err,
                Code::SourceUnreadable,
                format!("{}: {error}", args.file.display()),
            );
        }
    };
    let report_value = Report {
        schema_version: JSON_SCHEMA_VERSION,
        path: args.file.display().to_string(),
        sums,
    };
    let written = if args.json {
        serde_json::to_writer_pretty(&mut *out, &report_value)
            .map_err(std::io::Error::from)
            .and_then(|()| writeln!(out))
    } else {
        text(&report_value, out)
    };
    match written {
        Ok(()) => 0,
        Err(error) => report(err, Code::OutputFailed, error),
    }
}

fn text(report: &Report, out: &mut dyn Write) -> std::io::Result<()> {
    let Sums {
        size_bytes,
        sha256,
        sha512,
        sha1,
        md5,
    } = &report.sums;
    writeln!(
        out,
        "Hashes of {} ({})",
        report.path,
        format_size(*size_bytes, bonk_hal::Lang::En)
    )?;
    writeln!(out, "  sha256  {sha256}")?;
    writeln!(out, "  sha512  {sha512}")?;
    writeln!(out, "  sha1    {sha1}")?;
    writeln!(out, "  md5     {md5}")?;
    writeln!(
        out,
        "  sha1 and md5 can be forged: they tell a damaged download, never a replaced one"
    )
}
