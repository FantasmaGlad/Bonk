// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![cfg(not(feature = "gui"))]

mod support;

use std::process::Command;

fn bonk() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bonk"))
}

#[test]
fn without_a_command_it_shows_help() -> Result<(), Box<dyn std::error::Error>> {
    let output = bonk().env("DISPLAY", ":0").output()?;
    support::assert_code(&output, 0);
    assert!(String::from_utf8(output.stdout)?.contains("Usage: bonk"));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn requested_window_says_it_does_not_exist() -> Result<(), Box<dyn std::error::Error>> {
    let output = bonk().env("DISPLAY", ":0").arg("gui").output()?;
    support::assert_code(&output, 1);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("without a window"), "{error}");
    assert!(error.contains("E5003"), "{error}");
    Ok(())
}

#[test]
fn commands_work() -> Result<(), Box<dyn std::error::Error>> {
    support::assert_code(&bonk().args(["explain", "E2001"]).output()?, 0);
    support::assert_code(&bonk().args(["schema", "write"]).output()?, 0);
    Ok(())
}
