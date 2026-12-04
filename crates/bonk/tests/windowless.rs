#![cfg(not(feature = "gui"))]

mod common;

use std::process::Command;

fn bonk() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bonk"))
}

#[test]
fn without_a_command_it_shows_help() -> Result<(), Box<dyn std::error::Error>> {
    let sortie = bonk().env("DISPLAY", ":0").output()?;
    common::assert_code(&sortie, 0);
    assert!(String::from_utf8(sortie.stdout)?.contains("Usage: bonk"));
    assert!(sortie.stderr.is_empty());
    Ok(())
}

#[test]
fn requested_window_says_it_does_not_exist() -> Result<(), Box<dyn std::error::Error>> {
    let sortie = bonk().env("DISPLAY", ":0").arg("gui").output()?;
    common::assert_code(&sortie, 1);
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.contains("without a window"), "{erreur}");
    assert!(erreur.contains("E5003"), "{erreur}");
    Ok(())
}

#[test]
fn commands_work() -> Result<(), Box<dyn std::error::Error>> {
    common::assert_code(&bonk().args(["explain", "E2001"]).output()?, 0);
    common::assert_code(&bonk().args(["schema", "write"]).output()?, 0);
    Ok(())
}
