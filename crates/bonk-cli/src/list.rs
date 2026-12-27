// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Write};

use bonk_catalog::manifest::Image;
use bonk_catalog::search::disc_image_of_size;
use bonk_hal::{
    Disk, Eligibility, EnumerateError, FilterOptions, bus_label, evaluate, format_size, state_label,
};
use bonk_ops::job::{self, DriveInfo, InsertedDisc, Optical};
use clap::Args;
use schemars::JsonSchema;
use serde::Serialize;

use crate::catalog::Access;
use crate::config::ViewDefaults;
use crate::errors::{Code, report};
use crate::startup::Env;

const JSON_SCHEMA_VERSION: u32 = 1;

/// List the disks Bonk can write (read-only)
#[derive(Debug, Args)]
// Without it clap would reuse the doc comment above as long help.
#[command(long_about = None)]
pub(crate) struct ListArgs {
    /// JSON output, for scripts
    #[arg(long)]
    json: bool,

    /// Also show excluded or hidden disks, with the reason
    #[arg(long)]
    all: bool,

    /// Also offer internal non-system disks (stronger warning)
    #[arg(long)]
    show_internal: bool,

    /// Test mode: allow virtual disks (loop, zram, virtual machine)
    #[arg(long)]
    allow_virtual: bool,
}

impl ListArgs {
    pub(crate) fn all(&self) -> bool {
        self.all
    }

    pub(crate) fn json(&self) -> bool {
        self.json
    }
}

#[derive(Serialize, JsonSchema)]
struct Report<'a> {
    schema_version: u32,
    disks: Vec<Entry<'a>>,
    optical_drives: &'a [DriveInfo],
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Entry<'a> {
    #[serde(flatten)]
    pub(crate) disk: &'a Disk,
    pub(crate) eligibility: Eligibility,
}

pub(crate) fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Report)).unwrap_or_default()
}

fn selected(disks: &[Disk], options: FilterOptions, all: bool) -> Vec<Entry<'_>> {
    disks
        .iter()
        .map(|disk| Entry {
            disk,
            eligibility: evaluate(disk, options),
        })
        .filter(|entry| all || entry.eligibility.is_writable())
        .collect()
}

pub(crate) fn report_value(
    options: FilterOptions,
    all: bool,
    disks: &[Disk],
    drives: &[DriveInfo],
) -> Result<serde_json::Value, serde_json::Error> {
    let entries = selected(disks, options, all);
    serde_json::to_value(Report {
        schema_version: JSON_SCHEMA_VERSION,
        disks: entries,
        optical_drives: drives,
    })
}

pub(crate) fn optical_drives(optical: &Optical, catalog: &Access) -> Vec<DriveInfo> {
    let mut drives = detected_drives(optical);
    let sized = drives.iter().any(|drive| {
        drive
            .disc
            .as_ref()
            .is_some_and(|disc| disc.size_bytes.is_some())
    });
    if sized && let Some(saved) = (catalog.saved)(None) {
        recognize(&mut drives, &saved.images);
    }
    drives
}

pub(crate) fn detected_drives(optical: &Optical) -> Vec<DriveInfo> {
    job::optical_drives(optical).unwrap_or_else(|error| {
        log::warn!(target: "bonk::cli", code = error.code.id(); "{}", error.message);
        Vec::new()
    })
}

pub(crate) fn recognize(drives: &mut [DriveInfo], images: &[Image]) {
    for disc in drives.iter_mut().filter_map(|drive| drive.disc.as_mut()) {
        disc.catalog_image = disc
            .size_bytes
            .and_then(|bytes| disc_image_of_size(images, bytes))
            .map(|image| image.id.clone());
    }
}

pub(crate) fn run(
    args: &ListArgs,
    defaults: &ViewDefaults,
    disks: &[Disk],
    drives: &[DriveInfo],
    out: &mut dyn Write,
) -> io::Result<()> {
    let options = defaults.widen(FilterOptions {
        show_internal: args.show_internal,
        allow_virtual: args.allow_virtual,
    });
    let all = args.all || defaults.show_all;
    let entries = selected(disks, options, all);

    if args.json {
        let report = Report {
            schema_version: JSON_SCHEMA_VERSION,
            disks: entries,
            optical_drives: drives,
        };
        serde_json::to_writer_pretty(&mut *out, &report).map_err(io::Error::from)?;
        writeln!(out)
    } else {
        write_disks(&entries, all, out)?;
        write_drives(drives, out)
    }
}

fn write_disks(entries: &[Entry<'_>], all: bool, out: &mut dyn Write) -> io::Result<()> {
    if entries.is_empty() {
        writeln!(out, "No disk offered.")?;
        if !all {
            writeln!(out, "Use --all to see the excluded disks and why.")?;
        }
        return Ok(());
    }
    let header = ["ID", "PATH", "MODEL", "SIZE", "BUS", "STATE"];
    let rows: Vec<[String; 6]> = entries
        .iter()
        .map(|entry| {
            [
                entry.disk.id.clone(),
                entry.disk.path.clone(),
                entry.disk.model.clone(),
                format_size(entry.disk.size_bytes, bonk_hal::Lang::En),
                bus_label(entry.disk.bus, bonk_hal::Lang::En).to_owned(),
                state_label(&entry.eligibility, bonk_hal::Lang::En),
            ]
        })
        .collect();
    write_grid(out, header, &rows)
}

fn write_drives(drives: &[DriveInfo], out: &mut dyn Write) -> io::Result<()> {
    if drives.is_empty() {
        return Ok(());
    }
    writeln!(out)?;
    writeln!(out, "Optical drives:")?;
    let header = ["ID", "PATH", "MODEL", "BUS", "BURNS", "DISC", "IMAGE"];
    let rows: Vec<[String; 7]> = drives
        .iter()
        .map(|drive| {
            [
                drive.id.clone(),
                drive.path.clone(),
                drive.model.clone(),
                bus_label(drive.bus, bonk_hal::Lang::En).to_owned(),
                drive.families.join(", "),
                disc_label(drive.disc.as_ref()),
                drive
                    .disc
                    .as_ref()
                    .and_then(|disc| disc.catalog_image.clone())
                    .unwrap_or_default(),
            ]
        })
        .collect();
    write_grid(out, header, &rows)
}

fn disc_label(disc: Option<&InsertedDisc>) -> String {
    let Some(disc) = disc else {
        return "none".to_owned();
    };
    let kind = disc.kind.unwrap_or("unknown disc");
    let held = match disc.state {
        Some(state) => format!("{state} {kind}"),
        None => kind.to_owned(),
    };
    match &disc.volume {
        Some(volume) => format!("{held} ({volume})"),
        None => held,
    }
}

fn write_grid<const N: usize>(
    out: &mut dyn Write,
    header: [&str; N],
    rows: &[[String; N]],
) -> io::Result<()> {
    let mut widths = header.map(|h| h.chars().count());
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    write_row(out, &header.map(str::to_owned), &widths)?;
    for row in rows {
        write_row(out, row, &widths)?;
    }
    Ok(())
}

fn write_row<const N: usize>(
    out: &mut dyn Write,
    cells: &[String; N],
    widths: &[usize; N],
) -> io::Result<()> {
    let mut line = String::new();
    for (index, (cell, width)) in cells.iter().zip(widths).enumerate() {
        if index > 0 {
            line.push_str("  ");
        }
        line.push_str(cell);
        if index + 1 < cells.len() {
            line.extend(std::iter::repeat_n(' ', width - cell.chars().count()));
        }
    }
    writeln!(out, "{line}")
}

pub(crate) fn disks_or_exit<E, F>(err: &mut E, enumerate: F) -> Result<Vec<Disk>, u8>
where
    E: Write,
    F: Fn() -> Result<Vec<Disk>, EnumerateError>,
{
    enumerate().map_err(|error| {
        log::debug!(target: "bonk::cli", reason = error.to_string().as_str(); "enumeration failed");
        report(err, Code::of_enumeration(&error), error)
    })
}

pub(crate) fn run_list<O: Write, E: Write, F>(
    args: &ListArgs,
    view: &ViewDefaults,
    env: &Env,
    out: &mut O,
    err: &mut E,
    enumerate: F,
) -> u8
where
    F: Fn() -> Result<Vec<Disk>, EnumerateError>,
{
    log::debug!(target: "bonk::cli", all = args.all(), json = args.json(); "command list");
    let disks = match disks_or_exit(err, enumerate) {
        Ok(disks) => disks,
        Err(code) => return code,
    };
    let drives = optical_drives(&env.optical, &env.catalog);
    match run(args, view, &disks, &drives, out) {
        Ok(()) => 0,
        Err(error) => report(err, Code::OutputFailed, error),
    }
}
