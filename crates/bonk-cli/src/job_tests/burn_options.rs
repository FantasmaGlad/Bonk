// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_optical::sim::Sim;

use super::burn::{CD_R_BLOCKS, DRIVE_ID, blank, bonk, burn, burner};
use super::*;

#[test]
fn burn_test_runs_the_burn_with_the_laser_off() {
    let source = TempSource::new("burn-test", 5000);
    let args = [DRIVE_ID, &source.arg(), "--test", "--yes"];
    let (code, out, err) = burn(blank, &[&args[..], &["--json"]].concat());
    assert_eq!((code, err.as_str()), (0, ""));
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["test"], true);
    assert_eq!(done["burned"]["blocks"], 3);
    assert_eq!(done["verified"], false);
    assert_eq!(done["tray"], serde_json::Value::Null);
    let (code, out, _) = burn(blank, &args);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("Test burn finished, nothing written: the drive took 3 blocks from block 0 with the laser off\n"),
        "{out}"
    );
    assert!(
        out.contains("  Mode: test, the drive runs the burn with the laser off\n"),
        "{out}"
    );
    assert!(
        out.contains("  Verification: none, the disc stays blank\n"),
        "{out}"
    );
    assert!(!out.contains("Tray"), "{out}");
}

#[test]
fn burn_test_refuses_an_erasure_and_a_disc_without_a_test_mode() {
    let source = TempSource::new("burn-test-refused", 5000);
    let quiet = ["--yes", "--progress", "none"];
    let args = [DRIVE_ID, &source.arg(), "--test", "--erase"];
    let (code, _, err) = burn(blank, &[&args[..], &quiet[..]].concat());
    assert_eq!(code, EXIT_USAGE);
    assert!(
        err.contains("a test burn writes nothing, so it erases nothing [E0001]"),
        "{err}"
    );
    let dvd_plus_r = || Sim::blank(0x1B, CD_R_BLOCKS);
    let (code, _, err) = burn(
        dvd_plus_r,
        &[DRIVE_ID, &source.arg(), "--test", "--dry-run"],
    );
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(
        err.contains("a DVD+R disc cannot be burned in test mode: a test burn takes a blank CD-R, CD-RW or DVD-R [E2006]"),
        "{err}"
    );
}

#[test]
fn burn_asks_the_drive_for_the_speed_given() {
    let source = TempSource::new("burn-speed", 5000);
    let args = [DRIVE_ID, &source.arg(), "--speed", "4", "--yes"];
    let (code, out, err) = burn(blank, &args);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(
        out.contains("  Speed: 4x requested of the drive\n"),
        "{out}"
    );
    let (_, out, _) = burn(blank, &[&args[..], &["--json"]].concat());
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["speed"], 4);
    let (_, out, _) = burn(blank, &[DRIVE_ID, &source.arg(), "--yes", "--json"]);
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["speed"], serde_json::Value::Null);
    let refused = [
        DRIVE_ID,
        &source.arg(),
        "--speed",
        "0",
        "--yes",
        "--progress",
        "none",
    ];
    let (code, _, err) = burn(blank, &refused);
    assert_eq!(code, EXIT_USAGE);
    assert!(
        err.contains("a burn speed is a multiple of 1x, from 1 [E0001]"),
        "{err}"
    );
}

fn three_blanks() -> Sim {
    blank().inserting(&[true, true])
}

#[test]
fn burn_copies_awaits_each_blank_disc_and_reads_each_back() {
    let source = TempSource::new("burn-copies", 5000);
    let args = [DRIVE_ID, &source.arg(), "--copies", "3", "--yes"];
    let (code, out, err) = burn(three_blanks, &[&args[..], &["--progress", "json"]].concat());
    assert_eq!((code, err.as_str()), (0, ""));
    let lines: Vec<serde_json::Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let (last, progress) = lines.split_last().unwrap();
    assert_eq!(last["copies"], serde_json::json!({"asked": 3, "burned": 3}));
    let inserts: Vec<_> = progress
        .iter()
        .filter(|event| event["phase"] == "insert")
        .map(|event| event["copy"].clone())
        .collect();
    assert_eq!(
        inserts,
        [
            serde_json::json!({"number": 2, "of": 3}),
            serde_json::json!({"number": 3, "of": 3})
        ]
    );
    let (code, out, _) = burn(three_blanks, &args);
    assert_eq!(code, 0);
    assert!(
        out.contains("  Copies: 3 burned, each read back\n"),
        "{out}"
    );
    let plan = [DRIVE_ID, &source.arg(), "--copies", "3", "--dry-run"];
    let (_, out, _) = burn(blank, &plan);
    assert!(
        out.contains("  Copies: 3, the tray opens after each one for the next blank disc\n"),
        "{out}"
    );
    let (_, out, _) = burn(blank, &[DRIVE_ID, &source.arg(), "--yes"]);
    assert!(!out.contains("Copies"), "{out}");
}

#[test]
fn burn_copies_refuses_no_copy_and_test_copies() {
    let source = TempSource::new("burn-copies-refused", 5000);
    let quiet = ["--yes", "--progress", "none"];
    let none = [DRIVE_ID, &source.arg(), "--copies", "0"];
    let (code, _, err) = burn(blank, &[&none[..], &quiet[..]].concat());
    assert_eq!(code, EXIT_USAGE);
    assert!(
        err.contains("a burn makes one copy or more [E0001]"),
        "{err}"
    );
    let tested = [DRIVE_ID, &source.arg(), "--copies", "2", "--test"];
    let (code, _, err) = burn(blank, &[&tested[..], &quiet[..]].concat());
    assert_eq!(code, EXIT_USAGE);
    assert!(
        err.contains("a test burn writes nothing, so it makes no copies [E0001]"),
        "{err}"
    );
}

#[test]
fn burn_advises_keeping_the_system_awake_where_bonk_cannot() {
    let source = TempSource::new("burn-awake", 5000);
    let advice = "Termux does not keep the phone awake: run termux-wake-lock";
    let env = Env {
        optical: burner(blank),
        io: bonk_ops::job::Io {
            awake_advice: Some(advice),
            ..bonk_ops::job::Io::default()
        },
        ..Env::default()
    };
    let (code, out, err) = bonk(&env, &["burn", DRIVE_ID, &source.arg(), "--yes"]);
    assert_eq!(code, 0, "{err}");
    assert!(err.starts_with(&format!("Warning: {advice}\n")), "{err}");
    assert!(!out.contains(advice), "{out}");
    let (_, out, err) = bonk(&env, &["burn", DRIVE_ID, &source.arg(), "--dry-run"]);
    assert!(out.contains(&format!("  Warning: {advice}\n")), "{out}");
    assert!(!err.contains(advice), "{err}");
    let (_, out, err) = burn(blank, &[DRIVE_ID, &source.arg(), "--dry-run"]);
    assert!(
        !out.contains("Warning: Termux") && !err.contains("Termux"),
        "{out}{err}"
    );
}
