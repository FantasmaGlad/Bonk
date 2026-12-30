// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;
use std::process::{Command, Stdio};

use crate::session::Session;

pub(super) fn save(program: &Path, key: &str, value: &str) -> bool {
    let mut command = Command::new(program);
    bonk_hal::console::hide_child_console(&mut command);
    let saved = command
        .args(bonk_ui::command::config_set_args(key, value))
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success());
    if !saved {
        log::warn!(target: "bonk::gui", key = key; "setting not saved");
    }
    saved
}

pub(super) fn relaunch_command(program: &Path, session: &Session) -> Command {
    let mut command = session.restart(program);
    command.stdin(Stdio::null());
    command
}

pub(super) fn relaunch(program: &Path, session: &Session) -> bool {
    match relaunch_command(program, session).spawn() {
        Ok(_) => true,
        Err(error) => {
            log::warn!(target: "bonk::gui", error:% = error; "relaunch failed");
            false
        }
    }
}
