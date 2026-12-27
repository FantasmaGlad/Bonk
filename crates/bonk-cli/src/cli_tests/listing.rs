// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn default_list_shows_only_offered_disks() {
    let (code, out, err) = run_cli(&["list"], sample());
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("usb-key"), "{out}");
    assert!(out.contains("offered"), "{out}");
    assert!(!out.contains("nvme-system"), "{out}");
    assert!(!out.contains("sata-free"), "{out}");
}

#[test]
fn all_shows_the_excluded_with_the_reason() {
    let (code, out, _) = run_cli(&["list", "--all"], sample());
    assert_eq!(code, 0);
    assert!(
        out.contains("forbidden: system volume (/dev/nvme0n1p2)"),
        "{out}"
    );
    assert!(out.contains("/dev/nvme0n1p2 mounted on /"), "{out}");
    assert!(out.contains("hidden (internal bus"), "{out}");
}

#[test]
fn show_internal_offers_the_internal_disk_with_a_warning() {
    let (_, out, _) = run_cli(&["list", "--show-internal"], sample());
    assert!(out.contains("sata-free"), "{out}");
    assert!(out.contains("stronger confirmation"), "{out}");
    assert!(!out.contains("nvme-system"), "{out}");
}

#[test]
fn no_disk_gives_a_message_and_code_zero() {
    let (code, out, _) = run_cli(&["list"], vec![]);
    assert_eq!(code, 0);
    assert!(out.contains("No disk offered."), "{out}");
    assert!(out.contains("--all"), "{out}");
}

#[test]
fn aligned_columns() {
    let (_, out, _) = run_cli(&["list", "--all"], sample());
    let columns: Vec<usize> = out
        .lines()
        .filter_map(|l| l.find("/dev/").or_else(|| l.find("PATH")))
        .collect();
    assert_eq!(columns.len(), 4, "{out}");
    assert!(
        columns.windows(2).all(|w| w[0] == w[1]),
        "{columns:?}\n{out}"
    );
}

#[test]
fn json_is_valid_and_versioned() -> Result<(), serde_json::Error> {
    let (code, out, _) = run_cli(&["list", "--json", "--all"], sample());
    assert_eq!(code, 0);
    let json: Value = serde_json::from_str(&out)?;
    assert_eq!(json["schema_version"], 1);
    let disks = json["disks"].as_array().map_or(0, Vec::len);
    assert_eq!(disks, 3);
    assert_eq!(json["disks"][0]["id"], "nvme-system");
    assert_eq!(json["disks"][0]["eligibility"]["verdict"], "excluded");
    assert_eq!(json["disks"][1]["eligibility"]["verdict"], "offered");
    assert_eq!(json["disks"][2]["eligibility"]["verdict"], "hidden");
    Ok(())
}

#[test]
fn default_json_holds_only_offered_disks() -> Result<(), serde_json::Error> {
    let (_, out, _) = run_cli(&["list", "--json"], sample());
    let json: Value = serde_json::from_str(&out)?;
    assert_eq!(json["disks"].as_array().map_or(0, Vec::len), 1);
    assert_eq!(json["disks"][0]["id"], "usb-key");
    Ok(())
}

#[test]
fn json_without_disks_stays_valid_json() -> Result<(), serde_json::Error> {
    let (code, out, _) = run_cli(&["list", "--json"], vec![]);
    assert_eq!(code, 0);
    let json: Value = serde_json::from_str(&out)?;
    assert_eq!(json["disks"].as_array().map(Vec::len), Some(0));
    Ok(())
}

#[test]
fn enumeration_failure_gives_code_one_and_nothing_on_stdout() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = execute(
        ["bonk", "list"],
        &Env::default(),
        &mut out,
        &mut err,
        |_| Ok(()),
        || Err(EnumerateError::Unsupported { os: "test" }),
        |_| Ok(()),
    );
    assert_eq!(code, EXIT_RUNTIME_ERROR);
    assert!(out.is_empty());
    let err = String::from_utf8_lossy(&err);
    assert!(err.starts_with("bonk: error: "), "{err}");
}

#[test]
fn unknown_option_gives_the_usage_code() {
    let (code, out, _) = run_cli(&["list", "--wipe-all"], sample());
    assert_eq!(code, EXIT_USAGE);
    assert!(out.is_empty());
}

#[test]
fn disk_list_and_list_are_equivalent() {
    let short = run_cli(&["list", "--all"], sample());
    let long = run_cli(&["disk", "list", "--all"], sample());
    assert_eq!(short, long);
    assert_eq!(short.0, 0);
}

#[test]
fn info_by_id_or_by_path() {
    for target in ["usb-key", "/dev/sdb"] {
        let (code, out, err) = run_cli(&["info", target], sample());
        assert_eq!((code, err.as_str()), (0, ""), "{target}");
        assert!(out.contains("Identifier"), "{out}");
        assert!(out.contains("usb-key"), "{out}");
        assert!(out.contains("/dev/sdb"), "{out}");
        assert!(out.contains("offered"), "{out}");
    }
    assert_eq!(
        run_cli(&["disk", "info", "usb-key"], sample()),
        run_cli(&["info", "usb-key"], sample())
    );
}

#[test]
fn info_shows_partitions_and_reasons() {
    let (code, out, _) = run_cli(&["info", "nvme-system"], sample());
    assert_eq!(code, 0);
    assert!(out.contains("Partitions:"), "{out}");
    assert!(out.contains("/dev/nvme0n1p2"), "{out}");
    assert!(out.contains("mounted on /"), "{out}");
    assert!(out.contains("forbidden: system volume"), "{out}");
}

#[test]
fn info_follows_the_filter_settings() {
    let (_, default, _) = run_cli(&["info", "sata-free"], sample());
    assert!(default.contains("hidden"), "{default}");
    let (_, internal, _) = run_cli(&["info", "sata-free", "--show-internal"], sample());
    assert!(internal.contains("stronger confirmation"), "{internal}");
}

#[test]
fn info_json_is_versioned() -> Result<(), serde_json::Error> {
    let (code, out, _) = run_cli(&["info", "usb-key", "--json"], sample());
    assert_eq!(code, 0);
    let json: Value = serde_json::from_str(&out)?;
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["disk"]["id"], "usb-key");
    assert_eq!(json["disk"]["eligibility"]["verdict"], "offered");
    Ok(())
}

#[test]
fn info_of_an_unknown_disk_fails_without_writing_to_stdout() {
    let (code, out, err) = run_cli(&["info", "does-not-exist"], sample());
    assert_eq!(code, EXIT_RUNTIME_ERROR);
    assert!(out.is_empty());
    assert!(err.contains("disk not found: 'does-not-exist'"), "{err}");
    assert!(err.contains("bonk list --all"), "{err}");
}

#[test]
fn info_requires_a_target() {
    let (code, _, _) = run_cli(&["info"], sample());
    assert_eq!(code, EXIT_USAGE);
}
