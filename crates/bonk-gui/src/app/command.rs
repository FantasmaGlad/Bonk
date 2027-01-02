// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::exits::Exit;

pub(crate) fn run_json<S: AsRef<OsStr>>(program: &Path, args: &[S]) -> Result<Vec<u8>, String> {
    let output = command(program, args).output();
    answered(output.map_err(|error| not_started(program, &error))?)
}

pub(crate) fn run_json_through<S: AsRef<OsStr>>(
    program: &Path,
    args: &[S],
    exit: &Exit,
) -> Result<Option<Vec<u8>>, String> {
    exit.output(&mut command(program, args))
        .map_err(|error| not_started(program, &error))?
        .map(answered)
        .transpose()
}

fn command<S: AsRef<OsStr>>(program: &Path, args: &[S]) -> Command {
    let mut command = Command::new(program);
    bonk_hal::console::hide_child_console(&mut command);
    command.args(args).stdin(Stdio::null());
    command
}

fn not_started(program: &Path, error: &std::io::Error) -> String {
    format!("{}: cannot start: {error}", program.display())
}

fn answered(output: Output) -> Result<Vec<u8>, String> {
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr
            .lines()
            .rev()
            .find(|l| l.starts_with("bonk: error: "));
        return Err(line.map_or_else(
            || output.status.to_string(),
            |l| l["bonk: error: ".len()..].to_owned(),
        ));
    }
    Ok(output.stdout)
}
