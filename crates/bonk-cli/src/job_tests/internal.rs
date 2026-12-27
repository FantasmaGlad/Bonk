// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn internal_disk_refused_with_yes_alone() {
    let source = TempSource::new("internal-yes", 4096);
    let scenario = with_internal();
    let (code, _, err) =
        scenario.run(&["write", "sata-x", &source.arg(), "--yes", "--show-internal"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains(CONFIRMATION_REQUIRED), "{err}");
    assert!(err.contains("--force"), "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
}

#[test]
fn internal_disk_written_with_force_without_yes_or_question() {
    let source = TempSource::new("internal-force", 4096);
    let scenario = with_internal();
    let (code, _, err) = scenario.run(&[
        "write",
        "sata-x",
        &source.arg(),
        "--show-internal",
        "--force",
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(scenario.log().iter().any(|l| l == "unmount:sata-x"));
}

#[test]
fn force_stands_for_yes_on_a_key() {
    let source = TempSource::new("force-key", 4096);
    let (code, _, err) = Scenario::new().run(&["write", "usb-a", &source.arg(), "--force"]);
    assert_eq!(code, 0, "{err}");
}

#[test]
fn force_opens_neither_a_hidden_internal_disk_nor_a_system_disk() {
    let source = TempSource::new("force-forbidden", 4096);
    let scenario = with_internal();
    let (code, _, err) = scenario.run(&["write", "sata-x", &source.arg(), "--force"]);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(err.contains("E2001"), "{err}");
    let mut scenario = Scenario::new();
    scenario.enumerations = vec![vec![usb("S1"), system_disk()]];
    let (code, _, err) = scenario.run(&[
        "write",
        "nvme-sys",
        &source.arg(),
        "--force",
        "--show-internal",
    ]);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(scenario.log().is_empty());
}

#[test]
fn setting_does_not_allow_writing_to_an_internal_disk() {
    let source = TempSource::new("internal-setting", 4096);
    let mut scenario = with_internal();
    scenario.vars = vec![("BONK_VIEW_SHOW_INTERNAL".to_owned(), "1".to_owned())];
    let (code, _, err) = scenario.run(&["write", "sata-x", &source.arg(), "--force"]);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(err.contains("E2001"), "{err}");
    assert!(scenario.log().is_empty());
    let (code, out, _) = scenario.run(&["list"]);
    assert_eq!(code, 0);
    assert!(out.contains("sata-x"), "{out}");
}

#[test]
fn repairing_an_internal_disk_also_requires_force() {
    let scenario = with_internal();
    let (code, _, err) = scenario.run(&["repair-gpt", "sata-x", "--yes", "--show-internal"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains(CONFIRMATION_REQUIRED), "{err}");
}
