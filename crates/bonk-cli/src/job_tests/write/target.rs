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
    assert_eq!(scenario.log(), ["prepare:/dev/sdb"]);
    assert!(scenario.written(4096).iter().all(|b| *b == 0));
}

#[test]
fn disk_replaced_during_the_unmount_is_not_written() {
    let source = TempSource::new("replaced-unmount", 4096);
    let mut scenario = Scenario::new();
    scenario.enumerations = vec![vec![usb("S1")], vec![usb("S1")], vec![usb("S2")]];
    let (code, _, err) = write_to_key(&scenario, &source);
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(err.trim_end().ends_with("[E2002]"), "{err}");
    assert_eq!(scenario.log(), ["prepare:/dev/sdb", "unmount:usb-a"]);
}

#[test]
fn disk_replaced_after_the_last_enumeration_is_not_written() {
    let source = TempSource::new("swapped", 4096);
    for (held, code) in [(usb("S2"), "[E2002]"), (system_disk_at_sdb(), "[E2001]")] {
        let mut scenario = Scenario::new();
        scenario.while_held = Some(vec![held]);
        let (exit, out, err) = write_to_key(&scenario, &source);
        assert_eq!(exit, EXIT_TARGET_REFUSED);
        assert!(out.is_empty() && err.trim_end().ends_with(code), "{err}");
        assert!(scenario.written(4096).iter().all(|b| *b == 0));
    }
}

fn twins(left: Option<&str>, right: Option<&str>) -> Vec<Disk> {
    let twin = |path: &str, suffix: &str, location: Option<&str>| Disk {
        id: format!("usb-a-{suffix}"),
        path: path.to_owned(),
        location: location.map(str::to_owned),
        partitions: vec![],
        ..usb("S1")
    };
    vec![
        twin("/dev/sdb", "1", left),
        twin("/dev/sdc", "2", right),
        system_disk(),
    ]
}

fn write_to(scenario: &Scenario, id: &str, source: &TempSource) -> (u8, String, String) {
    scenario.run(&["write", id, &source.arg(), "--yes", "--progress", "none"])
}

#[test]
fn twins_exchanged_while_the_authorization_is_typed_are_not_written() {
    let source = TempSource::new("exchanged", 4096);
    let mut scenario = Scenario::new();
    scenario.enumerations = vec![twins(Some("left"), Some("right"))];
    scenario.while_held = Some(twins(Some("right"), Some("left")));
    let (exit, out, err) = write_to(&scenario, "usb-a-1", &source);
    assert_eq!(exit, EXIT_TARGET_REFUSED, "{err}");
    assert!(
        out.is_empty() && err.trim_end().ends_with("[E2002]"),
        "{err}"
    );
    assert!(scenario.written(4096).iter().all(|b| *b == 0));
}

#[test]
fn a_twin_plugged_while_the_authorization_is_typed_stops_the_write() {
    let source = TempSource::new("arrived", 4096);
    let mut arrived = twins(None, None);
    arrived[0].id = "usb-a".to_owned();
    let mut scenario = Scenario::new();
    scenario.while_held = Some(arrived);
    let (exit, _, err) = write_to_key(&scenario, &source);
    assert_eq!(exit, EXIT_TARGET_REFUSED, "{err}");
    assert!(err.trim_end().ends_with("[E2001]"), "{err}");
    assert!(scenario.written(4096).iter().all(|b| *b == 0));
}

#[test]
fn twins_without_a_port_are_refused_before_any_action() {
    let source = TempSource::new("unplaced", 4096);
    for unplaced in [
        twins(None, None),
        twins(Some("left"), None),
        twins(Some("same"), Some("same")),
    ] {
        let mut scenario = Scenario::new();
        scenario.enumerations = vec![unplaced];
        for id in ["usb-a-1", "usb-a-2"] {
            let (exit, _, err) = write_to(&scenario, id, &source);
            assert_eq!(exit, EXIT_TARGET_REFUSED, "{err}");
            assert!(err.trim_end().ends_with("[E2001]"), "{err}");
            assert!(err.contains("unplug the other disk"), "{err}");
        }
        assert!(scenario.log().is_empty(), "{:?}", scenario.log());
    }
}

#[test]
fn an_identifier_carried_twice_is_refused_before_any_action() {
    let source = TempSource::new("twice", 4096);
    let mut disks = twins(Some("left"), Some("right"));
    disks[1].id = disks[0].id.clone();
    disks[1].size_bytes *= 2;
    let mut scenario = Scenario::new();
    scenario.enumerations = vec![disks];
    let (exit, _, err) = write_to(&scenario, "usb-a-1", &source);
    assert_eq!(exit, EXIT_TARGET_REFUSED, "{err}");
    assert!(err.trim_end().ends_with("[E2001]"), "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
}

#[test]
fn twins_on_two_ports_are_written_one_after_the_other() {
    let mut scenario = Scenario::new();
    scenario.enumerations = vec![twins(Some("left"), Some("right"))];
    for (id, path, len) in [("usb-a-1", "/dev/sdb", 4096), ("usb-a-2", "/dev/sdc", 8192)] {
        let source = TempSource::new("both", len);
        let (exit, _, err) = write_to(&scenario, id, &source);
        assert_eq!(exit, 0, "{err}");
        assert_eq!(scenario.written(len), source.bytes());
        let opened = format!("open:{path}:ReadWrite");
        assert!(scenario.log().contains(&opened), "{:?}", scenario.log());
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
    assert_eq!(scenario.log(), ["prepare:/dev/sdb"]);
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
