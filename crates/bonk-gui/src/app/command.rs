// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;
use std::process::{Command, Stdio};

use crate::exits::Exit;

pub(crate) fn run_json<S: AsRef<std::ffi::OsStr>>(
    program: &Path,
    args: &[S],
) -> Result<Vec<u8>, String> {
    run_json_through(program, args, None)
}

pub(crate) fn run_json_through<S: AsRef<std::ffi::OsStr>>(
    program: &Path,
    args: &[S],
    outside_tor: Option<&Exit>,
) -> Result<Vec<u8>, String> {
    let mut command = Command::new(program);
    bonk_hal::console::hide_child_console(&mut command);
    command.args(args).stdin(Stdio::null());
    let output = match outside_tor {
        Some(exit) => exit.output(&mut command),
        None => command.output(),
    }
    .map_err(|e| format!("{}: cannot start: {e}", program.display()))?;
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
