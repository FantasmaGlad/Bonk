use bonk_optical::sim::Sim;

use super::burn::{CD_R_BLOCKS, DRIVE_ID, blank, burn};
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
