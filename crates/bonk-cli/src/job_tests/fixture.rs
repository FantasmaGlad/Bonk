// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use clap::Parser;

fn conflict(args: &[&str]) -> Option<&'static str> {
    let cli = crate::grammar::Cli::try_parse_from(args).expect("valid line");
    crate::fixture_guard::fixture_conflict(&cli.command)
}

#[test]
fn vault_refuses_fixture_on_a_real_disk() {
    assert!(conflict(&["bonk", "vault", "list", "usb-a"]).is_some());
    assert!(conflict(&["bonk", "vault", "init", "usb-a", "--yes"]).is_some());
    assert!(conflict(&["bonk", "vault", "init", "usb-a", "--dry-run"]).is_none());
    assert!(conflict(&["bonk", "vault", "list", "a.img", "--simulate"]).is_none());
}

#[test]
fn window_refuses_fixture() {
    assert!(conflict(&["bonk"]).is_some());
    assert!(conflict(&["bonk", "gui"]).is_some());
    assert!(conflict(&["bonk", "list"]).is_none());
}
