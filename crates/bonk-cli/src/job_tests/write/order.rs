// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn full_write_in_safeguard_order() {
    let source = TempSource::new("order", 1 << 20);
    let scenario = Scenario::new();
    let (code, out, err) = write_to_key(&scenario, &source);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(
        scenario.log(),
        [
            "prepare:/dev/sdb",
            "unmount:usb-a",
            "open:/dev/sdb:ReadWrite",
            "drop_cache",
            "rescan:/dev/sdb"
        ]
    );
    assert_eq!(scenario.written(1 << 20), source.bytes());
    assert_eq!(*scenario.awake.borrow(), ["Writing an image to a drive"]);
    assert!(out.contains("Unmounted: /run/media/u/A"), "{out}");
    assert!(out.contains("Verification: passed"), "{out}");
}

#[test]
fn unread_table_takes_nothing_from_the_write() {
    let source = TempSource::new("table-not-reread", 1 << 20);
    let mut scenario = Scenario::new();
    scenario.rescan_fails = true;
    let (code, out, err) = write_to_key(&scenario, &source);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        scenario.log().contains(&"rescan:/dev/sdb".to_owned()),
        "{:?}",
        scenario.log()
    );
    assert_eq!(scenario.written(1 << 20), source.bytes());
}

#[test]
fn simulated_write_rereads_no_table() {
    let source = TempSource::new("simulated-source", 4096);
    let target = TempSource::from_bytes("simulated-target", &[0; 4096]);
    let scenario = Scenario::new();
    let args = ["write", "--simulate", &target.arg(), &source.arg()];
    let (code, plan, err) = scenario.run(&[&args[..], &["--dry-run"]].concat());
    assert_eq!((code, err.as_str()), (0, ""), "{plan}");
    assert!(!plan.contains("reread_table"), "{plan}");
    let (code, out, err) = scenario.run(&[&args[..], &["--yes", "--progress", "none"]].concat());
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        !scenario.log().iter().any(|call| call.starts_with("rescan")),
        "{:?}",
        scenario.log()
    );
    assert!(scenario.awake.borrow().is_empty());
}

#[test]
fn without_yes_nothing_is_touched() {
    let source = TempSource::new("without-yes", 4096);
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&["write", "usb-a", &source.arg()]);
    assert_eq!(code, EXIT_USAGE);
    assert!(
        out.is_empty() && err.trim_end().ends_with("[E2004]"),
        "{err}"
    );
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
    assert!(scenario.awake.borrow().is_empty());
}

#[test]
fn dry_run_describes_without_doing_anything() {
    let source = TempSource::new("dry", 4096);
    let scenario = Scenario::new();
    let (code, out, _) = scenario.run(&["write", "usb-a", &source.arg(), "--dry-run"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("Plan (nothing is written)") && out.contains("Unmount: /run/media/u/A"),
        "{out}"
    );
    assert!(
        out.contains("unmount, write, flush, verify, repair_gpt_if_needed, reread_table"),
        "{out}"
    );
    assert!(scenario.log().is_empty());
    let (_, json, _) = scenario.run(&["write", "usb-a", &source.arg(), "--dry-run", "--json"]);
    let value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
    assert_eq!(value["event"], "plan");
    assert_eq!(value["target"]["id"], "usb-a");
    assert_eq!(value["unmount"][0], "/run/media/u/A");
    assert_eq!(value["route"], "raw");
    assert!(out.contains("Route: written as is"), "{out}");
    assert!(scenario.log().is_empty());
    assert!(scenario.awake.borrow().is_empty());
}

#[test]
fn windows_extraction_keeps_the_system_awake() {
    use bonk_core::pe::testing::{X86_64, pe};
    let loader = pe(X86_64, &[]);
    let iso = bonk_core::udf::testing::build(&[
        ("efi/boot/bootx64.efi", &loader),
        ("sources/install.wim", &[7u8; 4096]),
    ]);
    let source = TempSource::from_bytes("windows-awake", &iso);
    let scenario = Scenario::sized(128 << 20);
    let (code, out, err) = write_to_key(&scenario, &source);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("Verification: passed"), "{out}");
    assert_eq!(*scenario.awake.borrow(), ["Writing an image to a drive"]);
}

#[test]
fn elevation_refusal_reaches_the_unmount() {
    let source = TempSource::new("without-elevation", 4096);
    let scenario = Scenario::new();
    let (code, _, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--elevate",
        "never",
    ]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(scenario.seen_elevation.get(), Some(Elevation::Never));
}

#[test]
fn a_windows_drive_announces_the_write_before_its_first_block() {
    use bonk_core::pe::testing::{X86_64, pe};
    let loader = pe(X86_64, &[]);
    let iso = bonk_core::udf::testing::build(&[
        ("efi/boot/bootx64.efi", &loader),
        ("sources/install.wim", &[7u8; 4096]),
    ]);
    let source = TempSource::from_bytes("windows-announced", &iso);
    let sha256 = sha256_of(&iso);
    let phases = |scenario: &Scenario| -> Vec<String> {
        let args = [
            "write",
            "usb-a",
            &source.arg(),
            "--yes",
            "--sha256",
            &sha256,
            "--progress",
            "json",
        ];
        let (_, out, _) = scenario.run(&args);
        let mut phases: Vec<String> = out
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter_map(|event| event["phase"].as_str().map(str::to_owned))
            .collect();
        phases.dedup();
        phases
    };
    let mut unplugged = Scenario::sized(128 << 20);
    unplugged.faults.unplugged_after = Some(0);
    assert_eq!(phases(&unplugged), ["source", "authorize", "write"]);
    let mut refused = Scenario::sized(128 << 20);
    refused.open = Err(io::ErrorKind::PermissionDenied);
    assert_eq!(phases(&refused), ["source", "authorize"]);
}
