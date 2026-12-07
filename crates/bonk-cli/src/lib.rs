#![cfg_attr(
    test,
    allow(clippy::too_many_lines, reason = "a scenario test reads in one piece")
)]

mod cache;
mod capabilities;
mod catalog;
#[cfg(test)]
mod cli_tests;
mod command_line;
mod config;
mod debug;
mod diagnose;
mod dispatch;
mod errors;
mod fetch;
mod fixture;
mod fixture_guard;
mod format;
mod grammar;
mod gui;
mod hash;
mod info;
mod list;
mod logging;
#[cfg(test)]
mod man_tests;
mod network;
mod notices;
mod schema;
mod serve;
mod slot;
mod startup;
mod transfer;
mod vault;

pub use command_line::{check_args, check_command_line};
pub use config::{ViewDefaults, WindowRequest};

use std::ffi::OsString;
use std::io;
use std::process::ExitCode;

use bonk_hal::enumerate_disks;

use crate::dispatch::execute;
use crate::startup::Env;

/// Returns the process exit code (stable, 0 to 6: `bonk_ops::errors`). `gui` opens the window and returns
/// when it closes.
pub fn run<I, T, G>(args: I, gui: Option<G>) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
    G: FnOnce(WindowRequest) -> Result<(), String>,
{
    run_in(args, gui, Env::from_process())
}

fn run_in<I, T, G>(args: I, gui: Option<G>, env: Env) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
    G: FnOnce(WindowRequest) -> Result<(), String>,
{
    let windowless = gui.is_none();
    let gui = move |request| match gui {
        Some(open) => open(request),
        None => Err("this version is command line only, without a window".to_owned()),
    };
    // Unlocked streams: `execute` opens the window, while other threads log to stderr. A lock held for the
    // whole run would block them forever, the window's disk enumeration included.
    ExitCode::from(execute(
        args,
        &Env { windowless, ..env },
        &mut io::stdout(),
        &mut io::stderr(),
        logging::install,
        enumerate_disks,
        gui,
    ))
}

#[cfg(test)]
mod job_tests;
