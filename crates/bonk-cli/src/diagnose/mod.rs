// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::SystemTime;

use bonk_hal::{Disk, EnumerateError, FilterOptions, SourceRead, evaluate};
use clap::Args;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::errors::{Code, report};
use crate::list::Entry;
use crate::logging::iso8601;

mod redact;

use redact::{masked, redact, sanitize_reads, serials};

const SCHEMA_VERSION: u32 = 1;

/// Support report (read-only, JSON)
#[derive(Debug, Args)]
// Without it clap would reuse the doc comment above as long help.
#[command(long_about = None)]
pub(crate) struct DiagnoseArgs {
    /// Write the report to this file (refuses to overwrite an existing file) instead of the output
    #[arg(long, value_name = "FILE")]
    output: Option<PathBuf>,

    /// Keep serial numbers and the user name, masked by default
    #[arg(long)]
    include_serials: bool,

    /// Attach the raw enumeration sources (anonymized), replayable elsewhere with --fixture
    #[arg(long)]
    capture: bool,
}

impl DiagnoseArgs {
    pub(crate) fn include_serials(&self) -> bool {
        self.include_serials
    }

    pub(crate) fn capture(&self) -> bool {
        self.capture
    }
}

#[derive(Serialize, JsonSchema)]
struct Report<'a> {
    schema_version: u32,
    generated_at: String,
    bonk: Bonk,
    system: System,
    graphics: Graphics,
    redaction: Redaction,
    enumeration: Enumeration<'a>,
    /// Raw enumeration sources, when `--capture` is requested.
    capture: Option<Capture>,
}

/// Reads of the system sources, in the format `--fixture` replays.
#[derive(Serialize, JsonSchema)]
struct Capture {
    schema_version: u32,
    kind: &'static str,
    reads: Vec<SourceRead>,
}

#[derive(Serialize, JsonSchema)]
struct Bonk {
    version: &'static str,
}

#[derive(Serialize, JsonSchema)]
struct System {
    os: &'static str,
    family: &'static str,
    arch: &'static str,
    /// Kernel version, when the system gives it.
    kernel: Option<String>,
}

/// Graphical session: says whether the variables exist, never their value.
#[derive(Serialize, JsonSchema)]
struct Graphics {
    wayland_display: bool,
    wayland_socket: bool,
    x11_display: bool,
}

#[derive(Serialize, JsonSchema)]
struct Redaction {
    serials_and_user_masked: bool,
}

#[derive(Serialize, JsonSchema)]
struct Enumeration<'a> {
    ok: bool,
    error: Option<String>,
    /// All disks, with their verdict and all their reasons (like `bonk list --all`).
    disks: Vec<Entry<'a>>,
}

pub(crate) fn schema() -> Value {
    serde_json::to_value(schemars::schema_for!(Report)).unwrap_or_default()
}

pub(crate) struct Environment {
    pub(crate) now: SystemTime,
    pub(crate) kernel: Option<String>,
    pub(crate) user: Option<String>,
    pub(crate) has: fn(&str) -> bool,
}

impl Environment {
    pub(crate) fn system() -> Self {
        Self {
            now: SystemTime::now(),
            kernel: bonk_hal::platform::current().kernel_release(),
            user: std::env::var("USER")
                .or_else(|_| std::env::var("LOGNAME"))
                .or_else(|_| std::env::var("USERNAME"))
                .ok(),
            has: |name| std::env::var_os(name).is_some_and(|v| !v.is_empty()),
        }
    }
}

#[cfg(test)]
pub(crate) fn build(
    args: &DiagnoseArgs,
    env: &Environment,
    enumeration: &Result<Vec<Disk>, EnumerateError>,
) -> Result<Value, serde_json::Error> {
    build_with_capture(args, env, enumeration, None)
}

pub(crate) fn build_with_capture(
    args: &DiagnoseArgs,
    env: &Environment,
    enumeration: &Result<Vec<Disk>, EnumerateError>,
    reads: Option<&[SourceRead]>,
) -> Result<Value, serde_json::Error> {
    let (ok, error, disks) = match enumeration {
        Ok(disks) => (true, None, disks.as_slice()),
        Err(error) => (false, Some(error.to_string()), [].as_slice()),
    };
    let shown = shown(disks, args.include_serials);
    let report = Report {
        schema_version: SCHEMA_VERSION,
        generated_at: iso8601(env.now),
        bonk: Bonk {
            version: env!("CARGO_PKG_VERSION"),
        },
        system: System {
            os: std::env::consts::OS,
            family: std::env::consts::FAMILY,
            arch: std::env::consts::ARCH,
            kernel: env.kernel.clone(),
        },
        graphics: Graphics {
            wayland_display: (env.has)("WAYLAND_DISPLAY"),
            wayland_socket: (env.has)("WAYLAND_SOCKET"),
            x11_display: (env.has)("DISPLAY"),
        },
        redaction: Redaction {
            serials_and_user_masked: !args.include_serials,
        },
        enumeration: Enumeration {
            ok,
            error,
            disks: entries(&shown),
        },
        capture: reads.map(|reads| Capture {
            schema_version: 1,
            kind: "bonk-capture",
            reads: sanitize_reads(reads),
        }),
    };
    let mut value = serde_json::to_value(&report)?;
    if !args.include_serials {
        redact(&mut value, &serials(disks, reads), env.user.as_deref());
    }
    Ok(value)
}

fn shown(disks: &[Disk], include_serials: bool) -> Vec<Disk> {
    if include_serials {
        disks.to_vec()
    } else {
        disks.iter().map(masked).collect()
    }
}

fn entries(disks: &[Disk]) -> Vec<Entry<'_>> {
    disks
        .iter()
        .map(|disk| Entry {
            disk,
            eligibility: evaluate(disk, FilterOptions::default()),
        })
        .collect()
}

pub(crate) fn report_value(
    include_serials: bool,
    env: &Environment,
    enumeration: &Result<Vec<Disk>, EnumerateError>,
) -> Result<Value, serde_json::Error> {
    let args = DiagnoseArgs {
        output: None,
        include_serials,
        capture: false,
    };
    build_with_capture(&args, env, enumeration, None)
}

pub(crate) fn run(
    args: &DiagnoseArgs,
    env: &Environment,
    enumeration: &Result<Vec<Disk>, EnumerateError>,
    reads: Option<&[SourceRead]>,
    out: &mut dyn Write,
) -> io::Result<()> {
    let report = build_with_capture(args, env, enumeration, reads).map_err(io::Error::from)?;
    match &args.output {
        None => {
            serde_json::to_writer_pretty(&mut *out, &report).map_err(io::Error::from)?;
            writeln!(out)
        }
        Some(path) => {
            let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
            serde_json::to_writer_pretty(&mut file, &report).map_err(io::Error::from)?;
            writeln!(file)?;
            writeln!(out, "Report written to {}", path.display())
        }
    }
}

pub(crate) fn run_diagnose<O: Write, E: Write>(
    args: &DiagnoseArgs,
    out: &mut O,
    err: &mut E,
    enumerate: &dyn Fn() -> Result<Vec<Disk>, EnumerateError>,
) -> u8 {
    log::debug!(target: "bonk::cli", include_serials = args.include_serials(); "command diagnose");
    let (result, reads) = if args.capture() {
        let (result, reads) = bonk_hal::enumerate_disks_recorded();
        (result, Some(reads))
    } else {
        (enumerate(), None)
    };
    if let Err(error) = &result {
        log::debug!(target: "bonk::cli", reason = error.to_string().as_str(); "enumeration failed (reported in the report)");
    }
    match run(args, &Environment::system(), &result, reads.as_deref(), out) {
        Ok(()) => 0,
        Err(error) => report(
            err,
            Code::OutputFailed,
            format!("could not write the report: {error}"),
        ),
    }
}

#[cfg(test)]
mod tests;
