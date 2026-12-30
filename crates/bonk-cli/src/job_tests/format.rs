// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn new_partition_bytes() -> u64 {
    let plan = bonk_core::format::table::plan(
        DISK_SIZE as u64,
        512,
        bonk_core::format::table::TableKind::Gpt,
    )
    .expect("plan");
    plan.sectors() * 512
}

fn usb_with_new_partition(fs: &str) -> Disk {
    let mut disk = usb("S1");
    let mut part = partition("/dev/sdb1", &[], false);
    part.size_bytes = new_partition_bytes();
    part.fs_type = Some(fs.to_owned());
    disk.partitions = vec![part];
    disk
}

#[test]
fn formatting_a_key_goes_through_every_safeguard_then_reads_back() {
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&["format", "usb-a", "--label", "key", "--yes", "--json"]);
    assert_eq!(code, 0, "{err}");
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
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["filesystem"], "fat32");
    assert_eq!(value["table"], "gpt");
    assert_eq!(value["label"], "KEY");
    assert_eq!(value["verified"], true);
    assert_eq!(value["written_by"], "bonk");
    let written = scenario.written(1024);
    assert_eq!(&written[512..520], b"EFI PART");
}

#[test]
fn exfat_is_written_by_bonk_without_a_host_tool() {
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&[
        "format", "usb-a", "--fs", "exfat", "--label", "Café", "--yes", "--json",
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(
        !scenario.log().iter().any(|l| l.starts_with("format:")),
        "{:?}",
        scenario.log()
    );
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["filesystem"], "exfat");
    assert_eq!(value["written_by"], "bonk");
    assert_eq!(value["verified"], true);
}

#[test]
fn formatting_without_confirmation_or_as_a_plan_touches_nothing() {
    let scenario = Scenario::new();
    let (code, _, err) = scenario.run(&["format", "usb-a"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains("E2004"), "{err}");
    let (code, out, err) = scenario.run(&["format", "usb-a", "--dry-run"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Plan"), "{out}");
    assert!(out.contains("fat32 (default)"), "{out}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
    assert!(scenario.written(1024).iter().all(|b| *b == 0));
}

#[test]
fn formatting_a_system_or_internal_disk_obeys_the_filter_and_force() {
    let scenario = Scenario::new();
    let (code, _, err) = scenario.run(&["format", "nvme-sys", "--force", "--show-internal"]);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(scenario.log().is_empty());
    let scenario = with_internal();
    let (code, _, err) = scenario.run(&["format", "sata-x", "--yes", "--show-internal"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains(CONFIRMATION_REQUIRED), "{err}");
    let (code, _, err) = scenario.run(&["format", "sata-x", "--force", "--show-internal"]);
    assert_eq!(code, 0, "{err}");
}

#[test]
fn invalid_label_refused_before_any_action() {
    let scenario = Scenario::new();
    let (code, _, err) = scenario.run(&["format", "usb-a", "--yes", "--label", "far too long"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(scenario.log().is_empty());
}

fn ntfs_capability(available: bool) -> Capability {
    if available {
        Capability::yes("format.ntfs")
    } else {
        Capability::no(
            "format.ntfs",
            Missing::MissingTool,
            "tool missing: mkfs.ntfs",
        )
    }
}

#[test]
fn missing_tool_refuses_ntfs_without_touching_the_disk() {
    let mut scenario = Scenario::new();
    scenario.capabilities = vec![ntfs_capability(false)];
    let (code, _, err) = scenario.run(&["format", "usb-a", "--fs", "ntfs", "--yes"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("E7002"), "{err}");
    assert!(err.contains("mkfs.ntfs"), "{err}");
    assert!(scenario.log().is_empty());
}

#[test]
fn ntfs_never_formats_the_old_still_visible_partition() {
    let mut scenario = Scenario::new();
    scenario.capabilities = vec![ntfs_capability(true)];
    scenario.enumerations = vec![
        vec![usb("S1")],
        vec![usb("S1")],
        vec![usb("S1")],
        vec![usb("S1")],
        vec![usb_with_new_partition("")],
        vec![usb_with_new_partition("ntfs")],
    ];
    let (code, _, err) = scenario.run(&[
        "format", "usb-a", "--fs", "ntfs", "--label", "Café", "--yes",
    ]);
    assert_eq!(code, 0, "{err}");
    let log = scenario.log();
    assert!(log.contains(&"rescan:/dev/sdb".to_owned()), "{log:?}");
    assert_eq!(
        log.last().map(String::as_str),
        Some("format:/dev/sdb1:ntfs:Café")
    );
}

#[test]
fn only_a_file_system_bonk_reads_back_is_said_verified() {
    for (fs, verified) in [("ntfs", false), ("fat32", true), ("exfat", true)] {
        let mut scenario = Scenario::new();
        scenario.capabilities = vec![ntfs_capability(true)];
        scenario.enumerations = vec![
            vec![usb("S1")],
            vec![usb("S1")],
            vec![usb("S1")],
            vec![usb_with_new_partition("ntfs")],
        ];
        let (code, out, err) = scenario.run(&["format", "usb-a", "--fs", fs, "--yes", "--json"]);
        assert_eq!(code, 0, "{fs}: {err}");
        let done: serde_json::Value = serde_json::from_str(&out).expect("JSON");
        assert_eq!(done["verified"], verified, "{fs}");
    }
}

#[test]
fn ntfs_does_not_format_another_key_that_arrived_meanwhile() {
    let mut scenario = Scenario::new();
    scenario.capabilities = vec![ntfs_capability(true)];
    let mut other = usb_with_new_partition("");
    other.serial = Some("S2".to_owned());
    scenario.enumerations = vec![
        vec![usb("S1")],
        vec![usb("S1")],
        vec![usb("S1")],
        vec![usb("S1")],
        vec![usb_with_new_partition("")],
        vec![other],
    ];
    let (code, _, err) = scenario.run(&["format", "usb-a", "--fs", "ntfs", "--yes"]);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(err.trim_end().ends_with("[E2002]"), "{err}");
    assert!(
        !scenario.log().iter().any(|l| l.starts_with("format:")),
        "{:?}",
        scenario.log()
    );
}

fn formatted_twins(chosen: &str, other: &str) -> Vec<Disk> {
    let twin = |id: &str, name: &str, location: &str| {
        let mut disk = usb_with_new_partition("");
        id.clone_into(&mut disk.id);
        disk.path = format!("/dev/{name}");
        disk.location = Some(location.to_owned());
        disk.partitions[0].path = format!("/dev/{name}1");
        disk
    };
    vec![
        twin("usb-a-left", chosen, "left"),
        twin("usb-a-right", other, "right"),
    ]
}

fn format_twin(shown: Vec<Disk>, at_the_format: Vec<Disk>) -> (Scenario, u8, String) {
    let mut scenario = Scenario::new();
    scenario.capabilities = vec![ntfs_capability(true)];
    let mut blank = shown.clone();
    for disk in &mut blank {
        disk.partitions.clear();
    }
    scenario.while_held = Some(blank.clone());
    scenario.enumerations = vec![blank.clone(), blank.clone(), blank, shown, at_the_format];
    let (code, _, err) = scenario.run(&["format", "usb-a-left", "--fs", "ntfs", "--yes"]);
    (scenario, code, err)
}

#[test]
fn ntfs_formats_the_chosen_twin_under_the_name_it_now_has() {
    let (scenario, _, err) =
        format_twin(formatted_twins("sdb", "sdc"), formatted_twins("sdc", "sdb"));
    let formatted: Vec<String> = scenario
        .log()
        .into_iter()
        .filter(|call| call.starts_with("format:"))
        .collect();
    assert_eq!(formatted, ["format:/dev/sdc1:ntfs:"], "{err}");
}

#[test]
fn ntfs_does_not_format_beside_a_twin_that_lost_its_port() {
    let shown = formatted_twins("sdb", "sdc");
    let mut unplaced = shown.clone();
    unplaced[1].location = None;
    let (scenario, code, err) = format_twin(shown, unplaced);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(err.trim_end().ends_with("[E2001]"), "{err}");
    assert!(
        !scenario.log().iter().any(|l| l.starts_with("format:")),
        "{:?}",
        scenario.log()
    );
}

#[test]
fn ntfs_without_a_new_partition_formats_nothing() {
    let mut scenario = Scenario::new();
    scenario.capabilities = vec![ntfs_capability(true)];
    let (code, _, err) = scenario.run(&["format", "usb-a", "--fs", "ntfs", "--yes"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("E7001"), "{err}");
    assert!(!scenario.log().iter().any(|l| l.starts_with("format:")));
}

#[test]
fn ntfs_the_system_does_not_recognize_is_a_failure() {
    let mut scenario = Scenario::new();
    scenario.capabilities = vec![ntfs_capability(true)];
    scenario.enumerations = vec![
        vec![usb("S1")],
        vec![usb("S1")],
        vec![usb_with_new_partition("")],
    ];
    let (code, _, err) = scenario.run(&["format", "usb-a", "--fs", "ntfs", "--yes"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("does not recognize"), "{err}");
}

#[test]
fn ntfs_cancels_while_waiting_for_the_system() {
    let mut scenario = Scenario::new();
    scenario.capabilities = vec![ntfs_capability(true)];
    scenario.cancel_on_host_format = true;
    scenario.enumerations = vec![
        vec![usb("S1")],
        vec![usb("S1")],
        vec![usb_with_new_partition("")],
    ];
    let (code, _, err) = scenario.run(&["format", "usb-a", "--fs", "ntfs", "--yes"]);
    assert_eq!(code, crate::errors::EXIT_CANCELLED, "{err}");
    assert!(err.contains("file system"), "{err}");
}

#[test]
fn capabilities_says_why() {
    let mut scenario = Scenario::new();
    scenario.capabilities = vec![Capability::yes("write"), ntfs_capability(false)];
    let (code, out, _) = scenario.run(&["capabilities"]);
    assert_eq!(code, 0);
    assert!(out.contains("write"), "{out}");
    assert!(
        out.contains("format.ntfs    no: tool missing (tool missing: mkfs.ntfs)"),
        "{out}"
    );
    let (code, out, _) = scenario.run(&["capabilities", "--json"]);
    assert_eq!(code, 0);
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["capabilities"][1]["missing"], "missing_tool");
}

#[test]
fn fat32_states_its_per_file_limit_and_offers_exfat() {
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&["format", "usb-a", "--fs", "fat32", "--dry-run"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("4 GiB"), "{out}");
    assert!(out.contains("--fs exfat"), "{out}");

    let (code, json, err) =
        scenario.run(&["format", "usb-a", "--fs", "fat32", "--dry-run", "--json"]);
    assert_eq!((code, err.as_str()), (0, ""), "{json}");
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["file_size_limit_bytes"], (1u64 << 32) - 1);

    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&["format", "usb-a", "--fs", "exfat", "--dry-run"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.contains("4 GiB"), "{out}");
    let (_, json, _) = scenario.run(&["format", "usb-a", "--fs", "exfat", "--dry-run", "--json"]);
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(value["file_size_limit_bytes"].is_null(), "{json}");
}

fn key_to_repair() -> Scenario {
    use bonk_core::format::table::{TableKind, write_table};
    use bonk_core::format::{Filesystem, Ids};
    let mut image = MemoryDevice::new(8 << 20, 512).expect("valid geometry");
    write_table(
        &mut image,
        TableKind::Gpt,
        Filesystem::Fat32,
        None,
        &Ids::from_seed(b"key"),
        false,
    )
    .expect("table");
    let scenario = Scenario::new();
    scenario
        .device
        .clone()
        .write_at(0, image.as_bytes())
        .expect("copy");
    scenario
}

#[test]
fn repair_reads_back_the_table_on_the_key_and_through_the_system() {
    let scenario = key_to_repair();
    let (code, out, err) = scenario.run(&["repair-gpt", "usb-a", "--yes", "--json"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["needs_repair"], true, "{out}");
    assert!(
        value["findings_after"]
            .as_array()
            .is_some_and(|f| f.iter().all(|c| c != "gpt_backup_missing")),
        "{out}"
    );
    assert!(
        scenario
            .log()
            .iter()
            .any(|call| call.starts_with("rescan:")),
        "{:?}",
        scenario.log()
    );
}

#[test]
fn repair_the_key_does_not_keep_fails() {
    let mut scenario = key_to_repair();
    scenario.faults.lost_after = Some(32 << 20);
    let (code, _, err) = scenario.run(&["repair-gpt", "usb-a", "--yes"]);
    assert_eq!(code, crate::errors::EXIT_RUNTIME_ERROR, "{err}");
    assert!(err.trim_end().ends_with("[E4005]"), "{err}");
}

#[test]
fn repair_cancels_before_writing() {
    let mut scenario = Scenario::new();
    scenario.cancel = true;
    let (code, _, err) = scenario.run(&["repair-gpt", "usb-a", "--yes"]);
    assert_eq!(code, crate::errors::EXIT_CANCELLED, "{err}");
    assert!(err.contains("E4003"), "{err}");
    assert!(scenario.written(1 << 20).iter().all(|b| *b == 0));
}
