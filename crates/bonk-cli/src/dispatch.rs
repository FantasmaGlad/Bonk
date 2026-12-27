// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::ffi::OsString;
use std::io::Write;

use bonk_hal::{Disk, EnumerateError};
use bonk_ops::job;
use clap::CommandFactory;

use crate::config::WindowRequest;
use crate::errors::{Code, report};
use crate::grammar::{Cli, Command, DiskAction};
use crate::logging::Settings;
use crate::startup::{Env, Prepared, prepare};
use crate::{
    cache, capabilities, catalog, config, debug, diagnose, errors, format, grammar, gui, hash,
    info, licenses, list, network, schema, serve, transfer, vault,
};

pub(crate) fn execute<I, T, O, E, L, F, G>(
    args: I,
    env: &Env,
    out: &mut O,
    err: &mut E,
    install_log: L,
    enumerate: F,
    gui: G,
) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
    O: Write,
    E: Write,
    L: FnOnce(Settings) -> Result<(), String>,
    F: Fn() -> Result<Vec<Disk>, EnumerateError>,
    G: FnOnce(WindowRequest) -> Result<(), String>,
{
    let mut prepared = match prepare(args, env, err, install_log) {
        Ok(prepared) => prepared,
        Err(code) => return code,
    };
    let fixture_reads = prepared.fixture_reads.take();
    let fixture_enumerate;
    let enumerate: &dyn Fn() -> Result<Vec<Disk>, EnumerateError> = match &fixture_reads {
        Some(reads) => {
            log::info!(target: "bonk::cli", reads = reads.len(); "replaying a capture instead of reading the system");
            fixture_enumerate = move || bonk_hal::enumerate_disks_from_capture(reads);
            &fixture_enumerate
        }
        None => &enumerate,
    };
    let deps = job::Deps {
        enumerate,
        io: &env.io,
    };
    dispatch(prepared, env, &deps, out, err, gui)
}

fn open_window<E: Write, G>(
    env: &Env,
    view: crate::config::ViewDefaults,
    image: Option<String>,
    route: &network::Route,
    err: &mut E,
    gui: G,
) -> u8
where
    G: FnOnce(WindowRequest) -> Result<(), String>,
{
    let proxy = network::window_setting(route);
    gui::run_gui(
        env.privileged,
        WindowRequest { view, image, proxy },
        err,
        gui,
    )
}

fn dispatch<O, E, G>(
    prepared: Prepared,
    env: &Env,
    deps: &job::Deps<'_>,
    out: &mut O,
    err: &mut E,
    gui: G,
) -> u8
where
    O: Write,
    E: Write,
    G: FnOnce(WindowRequest) -> Result<(), String>,
{
    let Prepared {
        command,
        no_gui,
        quiet,
        view,
        route,
        ..
    } = prepared;
    let (enumerate, notices) = (deps.enumerate, &env.notices);
    match command {
        None | Some(Command::Gui(_)) if no_gui => {
            let _ = writeln!(err, "{}", Cli::command().render_help());
            report(err, Code::InvalidArgument, "--no-gui requires a command")
        }
        None if env.windowless => {
            let _ = writeln!(out, "{}", Cli::command().render_help());
            0
        }
        None => open_window(env, view, None, &route, err, gui),
        Some(Command::Gui(args)) => match args.image() {
            Ok(image) => open_window(env, view, image, &route, err, gui),
            Err(error) => report(err, Code::InvalidArgument, error),
        },
        Some(Command::Disk { action }) => run_disk(action, &view, env, deps, quiet, out, err),
        Some(Command::Write(args)) => transfer::run_write(&args, notices, deps, quiet, out, err),
        Some(Command::Burn(args)) => {
            transfer::run_burn(&args, &env.optical, notices, deps, quiet, out, err)
        }
        Some(Command::Verify(args)) => run_verify(&args, &view, env, deps, quiet, out, err),
        Some(Command::RepairGpt(args)) => transfer::run_repair(&args, deps, out, err),
        Some(Command::Backup(args)) => run_backup(&args, &view, env, deps, quiet, out, err),
        Some(Command::Hash(args)) => hash::run_hash(&args, out, err),
        Some(Command::Format(args)) => format::run_format(&args, deps, out, err),
        Some(Command::Vault { action }) => vault::run(&action, &view, env, deps, quiet, out, err),
        Some(Command::Capabilities(args)) => capabilities::run_capabilities(&args, deps, out, err),
        Some(Command::List(args)) => list::run_list(&args, &view, env, out, err, enumerate),
        Some(Command::Info(args)) => {
            info::run_info(&args, &view, &env.catalog, out, err, enumerate)
        }
        Some(Command::Config { action }) => config::run_config(&action, env, out, err),
        Some(Command::Network { action }) => {
            let variable = env.vars.iter().find(|(name, _)| name == "BONK_CATALOG_URL");
            let base = catalog::base_url(None, variable.map(|(_, url)| url.clone()));
            network::run(&action, &route, &base, &env.catalog.fetch, out, err)
        }
        Some(Command::Catalog { action }) => {
            catalog::run(&action, notices, &env.optical, deps, quiet, out, err)
        }
        Some(Command::Cache { action }) => cache::run(&action, out, err),
        Some(Command::Schema(args)) => schema::run_schema(&args, out, err),
        Some(Command::Completions { shell }) => grammar::run_completions(shell, out, err),
        Some(Command::ElevatedHelper {
            client_pid,
            pipe,
            disk,
        }) => match bonk_hal::platform::run_elevated_helper(client_pid, &pipe, disk) {
            Ok(()) => 0,
            Err(error) => report(err, Code::DeviceOpenDenied, error),
        },
        Some(Command::Serve) => serve::run_serve(env, view),
        Some(Command::Debug { action }) => debug::run_debug(action, out, err, enumerate),
        Some(Command::Explain(args)) => errors::run_explain(&args, out, err),
        Some(Command::Licenses) => licenses::run_licenses(out, err),
        Some(Command::Diagnose(args)) => diagnose::run_diagnose(&args, out, err, enumerate),
    }
}

fn run_backup(
    args: &transfer::BackupArgs,
    view: &crate::config::ViewDefaults,
    env: &Env,
    deps: &job::Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    if transfer::backs_up_a_disc(args, &env.optical) {
        transfer::run_backup_disc(args, env, deps, quiet, out, err)
    } else {
        transfer::run_backup(args, view, &env.notices, deps, quiet, out, err)
    }
}

fn run_verify(
    args: &transfer::VerifyArgs,
    view: &crate::config::ViewDefaults,
    env: &Env,
    deps: &job::Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    if transfer::verifies_a_disc(args, &env.optical) {
        transfer::run_verify_disc(args, env, deps, quiet, out, err)
    } else {
        transfer::run_verify(args, view, &env.notices, deps, quiet, out, err)
    }
}

fn run_disk<O: Write, E: Write>(
    action: DiskAction,
    view: &crate::config::ViewDefaults,
    env: &Env,
    deps: &job::Deps<'_>,
    quiet: bool,
    out: &mut O,
    err: &mut E,
) -> u8 {
    let (enumerate, notices) = (deps.enumerate, &env.notices);
    match action {
        DiskAction::List(args) => list::run_list(&args, view, env, out, err, enumerate),
        DiskAction::Info(args) => info::run_info(&args, view, &env.catalog, out, err, enumerate),
        DiskAction::Write(args) => transfer::run_write(&args, notices, deps, quiet, out, err),
        DiskAction::Verify(args) => run_verify(&args, view, env, deps, quiet, out, err),
        DiskAction::RepairGpt(args) => transfer::run_repair(&args, deps, out, err),
    }
}
