// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::Write;

use crate::config::WindowRequest;
use crate::errors::{Code, report};

pub(crate) fn run_gui<E: Write, G>(
    privileged: bool,
    request: WindowRequest,
    err: &mut E,
    gui: G,
) -> u8
where
    G: FnOnce(WindowRequest) -> Result<(), String>,
{
    if privileged {
        return report(
            err,
            Code::WindowUnavailable,
            "the window does not open as administrator: run again without sudo, it will ask \
             for authorization when writing; or use the command line (bonk --help)",
        );
    }
    if bonk_hal::console::detach_if_alone() {
        log::debug!(target: "bonk::cli", "own console closed");
    }
    log::debug!(target: "bonk::cli", "opening the window");
    match gui(request) {
        Ok(()) => 0,
        Err(error) => {
            log::debug!(target: "bonk::cli", reason = error.as_str(); "window failed to open");
            report(
                err,
                Code::WindowUnavailable,
                format!(
                    "could not open the graphical interface: {error}\n\
                     Use the command line: bonk --help"
                ),
            )
        }
    }
}
