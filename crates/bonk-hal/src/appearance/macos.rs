// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::process::{Command, Stdio};

pub(super) fn prefers_dark() -> Option<bool> {
    let output = Command::new("/usr/bin/defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(output) => Some(style_is_dark(output.status.success(), &output.stdout)),
        Err(error) => {
            log::info!(target: "bonk::hal", error:% = error; "appearance not read");
            None
        }
    }
}

fn style_is_dark(found: bool, stdout: &[u8]) -> bool {
    found && stdout.trim_ascii() == b"Dark"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_dark_style_is_dark() {
        assert!(style_is_dark(true, b"Dark\n"));
        assert!(!style_is_dark(false, b""));
        assert!(!style_is_dark(true, b"Light\n"));
    }
}
