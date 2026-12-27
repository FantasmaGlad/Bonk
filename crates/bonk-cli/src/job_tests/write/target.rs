// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn simulation_to_its_own_source_is_refused() {
    let source = TempSource::new("same-file", 4096);
    let before = source.bytes();
    let scenario = Scenario::new();
    let path = std::path::PathBuf::from(source.arg());
    let detour = path
        .parent()
        .map(|folder| folder.join(".").join(path.file_name().unwrap_or_default()))
        .unwrap_or_default()
        .display()
        .to_string();
    let image = source.arg();
    for target in [image.clone(), detour] {
        for rest in [&["--dry-run"][..], &["--yes", "--progress", "none"][..]] {
            let args = [
                &["write", "--simulate", target.as_str(), image.as_str()][..],
                rest,
            ]
            .concat();
            let (code, out, err) = scenario.run(&args);
            assert_eq!(code, EXIT_USAGE, "{target} {rest:?} : {out}");
            assert!(err.trim_end().ends_with("[E0001]"), "{err}");
        }
    }
    assert_eq!(source.bytes(), before, "the image was touched");
}

#[test]
fn forbidden_disk_is_refused_before_any_action() {
    let source = TempSource::new("forbidden", 4096);
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&[
        "write",
        "nvme-sys",
        &source.arg(),
        "--yes",
        "--show-internal",
        "--allow-virtual",
    ]);
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(
        out.is_empty() && err.trim_end().ends_with("[E2001]"),
        "{err}"
    );
    assert!(err.contains("system volume"), "{err}");
    assert!(scenario.log().is_empty());
}

#[test]
fn only_the_stable_id_names_a_target() {
    let source = TempSource::new("path", 4096);
    let scenario = Scenario::new();
    let (code, _, err) = scenario.run(&["write", "/dev/sdb", &source.arg(), "--yes"]);
    assert_eq!(code, 1);
    assert!(err.trim_end().ends_with("[E1003]"), "{err}");
    assert!(scenario.log().is_empty());
}

#[test]
fn disk_replaced_between_the_two_enumerations_is_not_written() {
    let source = TempSource::new("replaced", 4096);
    let mut scenario = Scenario::new();
    scenario.enumerations = vec![vec![usb("S1")], vec![usb("S2")]];
    let (code, out, err) = write_to_key(&scenario, &source);
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(
        out.is_empty() && err.trim_end().ends_with("[E2002]"),
        "{err}"
    );
    assert_eq!(scenario.log(), ["prepare:/dev/sdb", "unmount:usb-a"]);
    assert!(scenario.written(4096).iter().all(|b| *b == 0));
}

#[test]
fn disk_replaced_after_the_last_enumeration_is_not_written() {
    let source = TempSource::new("swapped", 4096);
    for (held, code) in [(usb("S2"), "[E2002]"), (system_disk_at_sdb(), "[E2001]")] {
        let mut scenario = Scenario::new();
        scenario.held = Some(held);
        let (exit, out, err) = write_to_key(&scenario, &source);
        assert_eq!(exit, EXIT_TARGET_REFUSED);
        assert!(out.is_empty() && err.trim_end().ends_with(code), "{err}");
        assert!(scenario.written(4096).iter().all(|b| *b == 0));
    }
}

fn system_disk_at_sdb() -> Disk {
    Disk {
        partitions: vec![partition("/dev/sdb1", &["/"], true)],
        ..usb("S1")
    }
}

#[test]
fn disk_forbidden_between_the_two_enumerations_is_not_written() {
    let source = TempSource::new("became", 4096);
    let mut scenario = Scenario::new();
    let mut now_system = usb("S1");
    now_system.partitions = vec![partition("/dev/sdb1", &["/"], true)];
    scenario.enumerations = vec![vec![usb("S1")], vec![now_system]];
    let (code, _, err) = write_to_key(&scenario, &source);
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(err.trim_end().ends_with("[E2001]"), "{err}");
    assert_eq!(scenario.log(), ["prepare:/dev/sdb", "unmount:usb-a"]);
}

#[test]
fn known_image_too_large_refused_before_unmounting() {
    let source = TempSource::new("large", DISK_SIZE + 512);
    let scenario = Scenario::new();
    let (code, _, err) = write_to_key(&scenario, &source);
    assert_eq!(code, EXIT_SOURCE);
    assert!(err.trim_end().ends_with("[E3003]"), "{err}");
    assert!(
        scenario.log().is_empty(),
        "nothing must be unmounted for an image that does not fit"
    );
}
