// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Write};
use std::path::PathBuf;

use bonk_core::write::{Control, Progress};
use bonk_hal::format_size;
use bonk_hal::notify::Step;
use bonk_ops::errors::Code;
use bonk_ops::job::{self, BurnDone, BurnJob, BurnOptions, Deps, JobError, Optical, Tray};
use clap::Args;

use super::args::{ElevateArg, ProgressMode};
use super::output::*;
use crate::catalog;
use crate::notices::Opener;

#[derive(Debug, Args)]
pub(crate) struct BurnArgs {
    #[arg(help = "Stable identifier of the optical drive")]
    pub(crate) drive: String,

    #[arg(
        required_unless_present = "image",
        conflicts_with = "image",
        help = "Image to burn"
    )]
    pub(crate) source: Option<PathBuf>,

    #[arg(
        long,
        value_name = "ID",
        conflicts_with = "sha256",
        help = "Image of the signed catalog (`bonk catalog list`): downloaded into the cache, checked, then burned"
    )]
    pub(crate) image: Option<String>,

    #[arg(
        long,
        value_name = "URL",
        requires = "image",
        conflicts_with = "source",
        help = "Catalog address (`BONK_CATALOG_URL`); its signature is checked wherever it comes from"
    )]
    pub(crate) catalog_url: Option<String>,

    #[arg(
        long,
        value_name = "DIR",
        requires = "image",
        conflicts_with = "source",
        help = "Download directory; by default the user's cache directory"
    )]
    pub(crate) cache_dir: Option<PathBuf>,

    #[arg(long, help = "Confirm the burn")]
    pub(crate) yes: bool,

    #[arg(long, help = "Describe the burn without writing")]
    pub(crate) dry_run: bool,

    #[arg(
        long,
        value_name = "HEX",
        help = "Published SHA-256 of the file, checked first"
    )]
    pub(crate) sha256: Option<String>,

    #[arg(
        long,
        requires = "image",
        conflicts_with = "source",
        help = "Burn a catalog image even when it is not a disc image: its bytes are burned as a file and may not start"
    )]
    pub(crate) anyway: bool,

    #[arg(long, help = "Erase a rewritable disc that holds data, then burn")]
    pub(crate) erase: bool,

    #[arg(
        long,
        help = "Burn with the laser off: the drive runs the whole burn and writes nothing"
    )]
    pub(crate) test: bool,

    #[arg(
        long,
        value_name = "X",
        help = "Burn speed as a multiple of the 1x speed of the disc, 4 for 4x; by default the drive chooses"
    )]
    pub(crate) speed: Option<u16>,

    #[arg(
        long,
        value_name = "N",
        default_value_t = 1,
        help = "Burn N discs: after each one is read back, the tray opens and the burn waits for the next blank disc"
    )]
    pub(crate) copies: u16,

    #[arg(long, help = "Do not read the disc back")]
    pub(crate) no_verify: bool,

    #[arg(
        long,
        value_enum,
        default_value_t = ElevateArg::Auto,
        help = "Missing rights to unmount the disc: auto (ask the system) or never"
    )]
    pub(crate) elevate: ElevateArg,

    #[arg(long, value_enum, default_value_t = ProgressMode::Auto, help = "Progress: auto, json or none")]
    pub(crate) progress: ProgressMode,

    #[arg(
        long,
        help = "Show each step and the end in the system's notifications (Linux, Windows)"
    )]
    pub(crate) notify: bool,

    #[arg(long, help = "Result as JSON")]
    pub(crate) json: bool,
}

impl BurnArgs {
    pub(crate) fn job(&self, source: PathBuf) -> BurnJob {
        BurnJob {
            drive: self.drive.clone(),
            source,
            expected_sha256: self.sha256.clone(),
            verify: !self.no_verify,
            erase: self.erase,
            test: self.test,
            speed: self.speed,
            copies: self.copies,
            dry_run: self.dry_run,
            yes: self.yes,
            elevation: self.elevate.into(),
        }
    }
}

pub(crate) fn run_burn(
    args: &BurnArgs,
    optical: &Optical,
    notices: &Opener,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    bonk_hal::interrupt::install();
    let advice = deps.io.awake_advice;
    if let Some(advice) = advice.filter(|_| !args.dry_run && !quiet) {
        let _ = writeln!(err, "Warning: {advice}");
    }
    let result = {
        let mut shown = sink(progress_mode(args.progress, quiet), &mut *out, &mut *err);
        notices.open(args.notify).watch(
            &mut shown,
            |progress| burn(args, optical, deps, progress),
            |done| {
                done.burned.filter(|_| !done.test).map(|_| Step::Burned {
                    verified: done.verified,
                })
            },
        )
    };
    end_progress_line(args.progress, err);
    print_outcome(result, args.progress, args.json, out, err, |done, out| {
        burn_lines(done, advice, out)
    })
}

fn burn(
    args: &BurnArgs,
    optical: &Optical,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<BurnDone, JobError> {
    let job = args.job(source(args, optical, deps, progress)?);
    job::burn(&job, optical, deps, progress)
}

fn source(
    args: &BurnArgs,
    optical: &Optical,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<PathBuf, JobError> {
    let Some(id) = &args.image else {
        return Ok(args.source.clone().unwrap_or_default());
    };
    if !args.yes && !args.dry_run {
        return Err(JobError {
            code: Code::ConfirmationRequired,
            message: "nothing downloaded or burned without --yes".to_owned(),
        });
    }
    let cache_dir = args.cache_dir.as_deref();
    let found = catalog::image_source(
        id,
        args.catalog_url.as_deref(),
        cache_dir,
        catalog::Route {
            to: catalog::Destination::Disc,
            anyway: args.anyway,
        },
    )?;
    let options = BurnOptions {
        erase: args.erase,
        test: args.test,
        speed: args.speed,
    };
    job::disc_takes(&args.drive, found.size_bytes, options, optical)?;
    catalog::download::fetch_found(id, found, cache_dir, deps, progress)
        .map(|kept| PathBuf::from(kept.path))
}

pub(crate) fn schema_burn() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(BurnDone)).unwrap_or_default()
}

fn burn_lines(done: &BurnDone, advice: Option<&str>, out: &mut dyn Write) -> io::Result<()> {
    match (&done.burned, done.test) {
        (None, _) => writeln!(out, "Plan (nothing is burned):")?,
        (Some(track), false) => writeln!(
            out,
            "Burn finished: {} blocks from block {}",
            track.blocks, track.start_block
        )?,
        (Some(track), true) => writeln!(
            out,
            "Test burn finished, nothing written: the drive took {} blocks from block {} with the laser off",
            track.blocks, track.start_block
        )?,
    }
    disc_lines(done, out)?;
    if let Some(advice) = advice.filter(|_| done.burned.is_none()) {
        writeln!(out, "  Warning: {advice}")?;
    }
    writeln!(
        out,
        "  Source: {} ({}, {})",
        done.source.path,
        done.source.format,
        format_size(done.image_bytes, bonk_hal::Lang::En)
    )?;
    writeln!(out, "  Image: {}", image_line(&done.image))?;
    if done.sha256_checked {
        writeln!(out, "  File hash: matches")?;
    }
    writeln!(out, "  SHA-256: {}", done.sha256)?;
    match (&done.burned, done.verified) {
        (None, _) => {}
        (Some(_), _) if done.test => {
            writeln!(out, "  Verification: none, the disc stays blank")?;
        }
        (Some(_), true) => writeln!(
            out,
            "  Verification: passed, the disc reads back as the image"
        )?,
        (Some(_), false) => writeln!(out, "  Verification: not requested")?,
    }
    if let Some(line) = copies_line(done) {
        writeln!(out, "  Copies: {line}")?;
    }
    match &done.tray {
        None => Ok(()),
        Some(tray) => writeln!(out, "  Tray: {}", tray_line(tray)),
    }
}

fn disc_lines(done: &BurnDone, out: &mut dyn Write) -> io::Result<()> {
    writeln!(
        out,
        "  Drive: {} ({}, {})",
        done.drive.id, done.drive.path, done.drive.model
    )?;
    writeln!(
        out,
        "  Disc: {}, {} free{}",
        done.disc.kind,
        format_size(done.disc.free_bytes, bonk_hal::Lang::En),
        if done.disc.erase { " once erased" } else { "" }
    )?;
    match (done.disc.erase, done.burned.is_some()) {
        (false, _) => {}
        (true, false) => writeln!(
            out,
            "  Warning: the data on this {} is erased before the burn",
            done.disc.kind
        )?,
        (true, true) => writeln!(out, "  Erased: the data the {} held", done.disc.kind)?,
    }
    if done.test {
        writeln!(
            out,
            "  Mode: test, the drive runs the burn with the laser off"
        )?;
    } else if done.burned.is_none() && done.disc.write_once {
        writeln!(
            out,
            "  Warning: an interrupted burn leaves this {} unusable",
            done.disc.kind
        )?;
    }
    if let Some(speed) = done.speed {
        writeln!(out, "  Speed: {speed}x requested of the drive")?;
    }
    if !done.unmounted.is_empty() {
        writeln!(out, "  Unmounted: {}", done.unmounted.join(", "))?;
    }
    Ok(())
}

fn copies_line(done: &BurnDone) -> Option<String> {
    let copies = done.copies;
    match (copies.asked, &done.burned, done.verified) {
        (0 | 1, _, _) => None,
        (asked, None, _) => Some(format!(
            "{asked}, the tray opens after each one for the next blank disc"
        )),
        (_, Some(_), true) => Some(format!("{} burned, each read back", copies.burned)),
        (_, Some(_), false) => Some(format!("{} burned", copies.burned)),
    }
}

fn tray_line(tray: &Tray) -> String {
    let reinsert = "eject and reinsert the disc so the system reads what was burned";
    match tray {
        Tray::Reloaded => {
            "disc ejected and loaded back, the system reads what was burned".to_owned()
        }
        Tray::Ejected => {
            "open, push the disc back in so the system reads what was burned".to_owned()
        }
        Tray::Kept => format!("the drive does not eject on command: {reinsert}"),
        Tray::Failed { error } => format!("{error}: {reinsert}"),
    }
}
