// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Duration;

use bonk_hal::{Bus, DiskKind, Partition};

use super::*;

fn disk() -> Disk {
    Disk {
        id: "usb-SanDisk_Cruzer_4C530001-0:0".to_owned(),
        path: "/dev/sdb".to_owned(),
        model: "SanDisk Cruzer".to_owned(),
        serial: Some("4C530001".to_owned()),
        size_bytes: 16_008_609_792,
        bus: Bus::Usb,
        kind: DiskKind::Physical,
        removable_flag: true,
        logical_block_size: None,
        location: None,
        fs_type: None,
        holders: vec![],
        partitions: vec![Partition {
            path: "/dev/sdb1".to_owned(),
            label: Some("KEY".to_owned()),
            fs_type: Some("vfat".to_owned()),
            size_bytes: 15_000_000_000,
            mount_points: vec!["/run/media/alice/KEY".to_owned()],
            holders: vec![],
            is_system_volume: false,
            is_active_esp: false,
        }],
    }
}

fn env() -> Environment {
    Environment {
        now: std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        kernel: Some("6.8.0-test".to_owned()),
        user: Some("alice".to_owned()),
        has: |name| name == "DISPLAY",
    }
}

fn args(include_serials: bool) -> DiagnoseArgs {
    DiagnoseArgs {
        output: None,
        include_serials,
        capture: false,
    }
}

#[test]
fn complete_versioned_report() -> Result<(), serde_json::Error> {
    let report = build(&args(false), &env(), &Ok(vec![disk()]))?;
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["generated_at"], "2023-11-14T22:13:20.000Z");
    assert_eq!(report["bonk"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["system"]["kernel"], "6.8.0-test");
    assert_eq!(report["graphics"]["x11_display"], true);
    assert_eq!(report["graphics"]["wayland_display"], false);
    assert_eq!(report["enumeration"]["ok"], true);
    assert_eq!(
        report["enumeration"]["disks"][0]["eligibility"]["verdict"],
        "offered"
    );
    assert_eq!(report["redaction"]["serials_and_user_masked"], true);
    Ok(())
}

#[test]
fn serial_and_user_masked_everywhere_by_default() -> Result<(), serde_json::Error> {
    let report = build(&args(false), &env(), &Ok(vec![disk()]))?;
    let text = report.to_string();
    assert!(!text.contains("4C530001"), "{text}");
    assert!(!text.contains("alice"), "{text}");
    assert_eq!(report["enumeration"]["disks"][0]["serial"], "<serial>");
    assert_eq!(
        report["enumeration"]["disks"][0]["id"],
        "usb-SanDisk_Cruzer_<serial>-0:0"
    );
    assert_eq!(
        report["enumeration"]["disks"][0]["partitions"][0]["mount_points"][0],
        "/run/media/<user>/KEY"
    );
    assert_eq!(report["enumeration"]["disks"][0]["model"], "SanDisk Cruzer");
    assert_eq!(
        report["enumeration"]["disks"][0]["partitions"][0]["label"],
        "KEY"
    );
    Ok(())
}

#[test]
fn include_serials_keeps_everything() -> Result<(), serde_json::Error> {
    let report = build(&args(true), &env(), &Ok(vec![disk()]))?;
    let text = report.to_string();
    assert!(
        text.contains("4C530001") && text.contains("alice"),
        "{text}"
    );
    assert_eq!(report["redaction"]["serials_and_user_masked"], false);
    Ok(())
}

#[test]
fn user_name_does_not_spoil_other_words() -> Result<(), serde_json::Error> {
    let mut with_alias = disk();
    with_alias.model = "alice in wonderland".to_owned();
    with_alias.partitions[0].mount_points =
        vec!["/home/alice2/x".to_owned(), "/srv/alice".to_owned()];
    let report = build(&args(false), &env(), &Ok(vec![with_alias]))?;
    let partition = &report["enumeration"]["disks"][0]["partitions"][0]["mount_points"];
    assert_eq!(partition[0], "/home/alice2/x");
    assert_eq!(partition[1], "/srv/<user>");
    assert_eq!(
        report["enumeration"]["disks"][0]["model"],
        "alice in wonderland"
    );
    Ok(())
}

#[test]
fn too_short_name_is_not_masked() -> Result<(), serde_json::Error> {
    let mut short = env();
    short.user = Some("al".to_owned());
    let report = build(&args(false), &short, &Ok(vec![disk()]))?;
    assert!(report.to_string().contains("/run/media/alice/KEY"));
    Ok(())
}

#[test]
fn enumeration_failure_is_reported_without_failing() -> Result<(), serde_json::Error> {
    let report = build(
        &args(false),
        &env(),
        &Err(EnumerateError::Unsupported { os: "test" }),
    )?;
    assert_eq!(report["enumeration"]["ok"], false);
    assert!(
        report["enumeration"]["error"]
            .as_str()
            .is_some_and(|e| e.contains("test"))
    );
    assert_eq!(
        report["enumeration"]["disks"].as_array().map(Vec::len),
        Some(0)
    );
    Ok(())
}

#[test]
fn report_holds_no_environment_variable_value() -> Result<(), serde_json::Error> {
    let report = build(&args(false), &env(), &Ok(vec![]))?;
    assert!(
        report["graphics"]
            .as_object()
            .is_some_and(|g| g.values().all(Value::is_boolean))
    );
    Ok(())
}

fn udev_read(path: &str, content: &str) -> SourceRead {
    SourceRead {
        path: path.to_owned(),
        kind: "file".to_owned(),
        ok: true,
        bytes: Some(content.len()),
        error: None,
        micros: 1,
        content: Some(content.to_owned()),
    }
}

fn windows_disk(serial: Option<&str>, id: &str, location: Option<&str>) -> Disk {
    Disk {
        id: id.to_owned(),
        path: r"\\.\PhysicalDrive1".to_owned(),
        serial: serial.map(str::to_owned),
        location: location.map(str::to_owned),
        partitions: Vec::new(),
        ..disk()
    }
}

#[test]
fn a_serial_is_masked_in_every_case_and_spelling() -> Result<(), serde_json::Error> {
    let port = "usbstor-disk-ven_general-prod_udisk-7-2e0b4c3c-0-aa_bb-00c-0";
    let disks = [
        windows_disk(
            Some("AA_BB 00C"),
            "usb-AA_BB_00C-usbstor-disk-ven_general-prod_udisk-7-2e0b4c3c-0-aa_bb-00c-0",
            Some(port),
        ),
        windows_disk(Some("S1"), "usb-S1-2", Some("1-0:1:s1-7")),
        windows_disk(
            None,
            "disk-usbstor-disk-ven_x-prod_y-rev_1-0a1b2c3d4e-0",
            None,
        ),
        windows_disk(None, "wwn-0x5000CCA01234", None),
        windows_disk(None, "nvme-eui.002538bc31bf297e", None),
    ];
    let report = build(&args(false), &env(), &Ok(disks.to_vec()))?;
    let shown = |at: usize, field: &str| {
        report["enumeration"]["disks"][at][field]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(
        shown(0, "id"),
        "usb-<serial>-usbstor-disk-ven_general-prod_udisk-7-2e0b4c3c-0-<serial>-0"
    );
    assert_eq!(
        shown(0, "location"),
        "usbstor-disk-ven_general-prod_udisk-7-2e0b4c3c-0-<serial>-0"
    );
    assert_eq!(shown(1, "serial"), "<serial>");
    assert_eq!(shown(1, "id"), "usb-<serial>-2");
    assert_eq!(shown(1, "location"), "1-0:1:<serial>-7");
    assert_eq!(shown(2, "id"), "disk-<serial>");
    assert_eq!(shown(3, "id"), "wwn-<serial>");
    assert_eq!(shown(4, "id"), "nvme-eui.<serial>");
    let kept = build(&args(true), &env(), &Ok(disks.to_vec()))?.to_string();
    assert!(kept.contains("0x5000CCA01234") && kept.contains(port));
    Ok(())
}

#[test]
fn a_capture_masks_the_serial_in_links_and_in_every_serial_property()
-> Result<(), serde_json::Error> {
    let udev = "S:disk/by-id/usb-Key_Ab1-0:0\nE:ID_SERIAL_SHORT=Ab1\nE:ID_SCSI_SERIAL=ZX81ZX81\nE:SCSI_IDENT_SERIAL=ZX82ZX82\nE:ID_USB_SERIAL=Key_Ab1\nE:ID_VENDOR=ab1corp\n";
    let reads = [udev_read("/run/udev/data/b8:16", udev)];
    let failed = Err(EnumerateError::Unsupported { os: "test" });
    let report = build_with_capture(&args(false), &env(), &failed, Some(&reads))?;
    assert_eq!(
        report["capture"]["reads"][0]["content"],
        "S:disk/by-id/usb-Key_<serial>-0:0\nE:ID_SERIAL_SHORT=<serial>\nE:ID_SCSI_SERIAL=<serial>\nE:SCSI_IDENT_SERIAL=<serial>\nE:ID_USB_SERIAL=<serial>\nE:ID_VENDOR=ab1corp"
    );
    Ok(())
}

const SAS: &str = "S:disk/by-id/scsi-35000c500a1b2c3d4\nS:disk/by-id/scsi-SSEAGATE_ST4000NM0023_ZA1SECRET\nE:ID_SERIAL=35000c500a1b2c3d4\nE:ID_SERIAL_SHORT=5000c500a1b2c3d4\nE:ID_SCSI_SERIAL=ZA1SECRET\nE:ID_MODEL=ST4000NM0023\n";

#[test]
fn every_serial_udev_knows_is_masked_in_the_links_of_a_capture() -> Result<(), serde_json::Error> {
    let lone = "S:disk/by-id/virtio-vol0a1b2c3d\nE:ID_SERIAL=vol0a1b2c3d\n";
    let reads = [
        udev_read("/run/udev/data/b8:32", SAS),
        udev_read("/run/udev/data/b252:0", lone),
        udev_read("/proc/swaps", "/dev/disk/by-id/scsi-SX_za1secret-part2"),
    ];
    let failed = Err(EnumerateError::Unsupported { os: "test" });
    for include_serials in [false, true] {
        let args = args(include_serials);
        let report = build_with_capture(&args, &env(), &failed, Some(&reads))?;
        let read = |at: usize| report["capture"]["reads"][at]["content"].clone();
        assert_eq!(
            read(0),
            "S:disk/by-id/scsi-3<serial>\nS:disk/by-id/scsi-SSEAGATE_ST4000NM0023_<serial>\nE:ID_SERIAL=<serial>\nE:ID_SERIAL_SHORT=<serial>\nE:ID_SCSI_SERIAL=<serial>\nE:ID_MODEL=ST4000NM0023"
        );
        assert_eq!(
            read(1),
            "S:disk/by-id/virtio-<serial>\nE:ID_SERIAL=<serial>"
        );
        if !include_serials {
            assert_eq!(read(2), "/dev/disk/by-id/scsi-SX_<serial>-part2");
        }
    }
    Ok(())
}

#[test]
fn a_scsi_identifier_shows_no_serial_its_disk_does_not_know() -> Result<(), serde_json::Error> {
    let known = Some("5000c500a1b2c3d4");
    let disks = [
        windows_disk(known, "scsi-35000c500a1b2c3d4", Some("pci-0000:01:00.0")),
        windows_disk(known, "scsi-SHP_EG_ZA1SECRET", Some("pci-0000:01:00.0")),
        windows_disk(None, "scsi-0QEMU_QEMU_HARDDISK_ZA1SECRET", None),
    ];
    let report = build(&args(false), &env(), &Ok(disks.to_vec()))?;
    let id = |at: usize| report["enumeration"]["disks"][at]["id"].clone();
    assert_eq!(id(0), "scsi-3<serial>");
    assert_eq!(id(1), "scsi-<serial>");
    assert_eq!(id(2), "scsi-<serial>");
    Ok(())
}

#[test]
fn failed_enumeration_leaks_no_serial_number() -> Result<(), serde_json::Error> {
    let reads = vec![
        udev_read("/sys/block/sda/device/serial", "S4X9NF0M123456\n"),
        udev_read(
            "/run/udev/data/b8:0",
            "S:disk/by-id/usb-SanDisk_Cruzer_4C530001-0:0\nE:ID_SERIAL_SHORT=4C530001\n",
        ),
    ];
    let failed = Err(EnumerateError::Unsupported { os: "test" });
    let text = build_with_capture(&args(false), &env(), &failed, Some(&reads))?.to_string();
    for serial in ["S4X9NF0M123456", "4C530001"] {
        assert!(!text.contains(serial), "serial left in clear");
    }
    Ok(())
}

#[test]
fn capture_masks_what_identifies_hardware_and_keeps_what_replay_needs()
-> Result<(), serde_json::Error> {
    let udev = "S:disk/by-id/usb-SanDisk_Cruzer_4C530001-0:0\nS:disk/by-id/wwn-0x5000cca\nS:disk/by-uuid/1DCD-D51A\nS:disk/by-label/MY_KEY\nE:ID_SERIAL_SHORT=4C530001\nE:ID_WWN=0x5000cca\nE:ID_FS_UUID=1DCD-D51A\nE:ID_FS_LABEL=MA_CLE\nE:ID_FS_TYPE=vfat\nE:ID_BUS=usb\nE:ID_PART_ENTRY_TYPE=c12a7328\n";
    let reads = vec![
        udev_read("/run/udev/data/b8:17", udev),
        udev_read(
            "/proc/self/mountinfo",
            "90 44 8:17 / /run/media/alice/KEY rw - vfat /dev/sdb1 rw\n",
        ),
    ];
    let report = build_with_capture(&args(false), &env(), &Ok(vec![disk()]), Some(&reads))?;
    let text = report.to_string();
    for (field, value) in [
        ("serial number", "4C530001"),
        ("WWN", "0x5000cca"),
        ("file system UUID", "1DCD-D51A"),
        ("label", "MY_KEY"),
        ("user name", "alice"),
    ] {
        assert!(!text.contains(value), "{field} present in the capture");
    }
    let udev_out = report["capture"]["reads"][0]["content"]
        .as_str()
        .ok_or_else(|| serde_json::Error::io(std::io::Error::other("content")))?;
    for kept in [
        "E:ID_FS_TYPE=vfat",
        "E:ID_BUS=usb",
        "E:ID_PART_ENTRY_TYPE=c12a7328",
        "S:disk/by-id/",
        "E:ID_SERIAL_SHORT=<serial>",
        "E:ID_FS_UUID=<masked>",
    ] {
        assert!(udev_out.contains(kept), "{kept} lost: {udev_out}");
    }
    assert_eq!(report["capture"]["kind"], "bonk-capture");
    assert_eq!(
        report["capture"]["reads"][1]["content"],
        "90 44 8:17 / /run/media/<user>/KEY rw - vfat /dev/sdb1 rw\n"
    );
    assert!(build(&args(false), &env(), &Ok(vec![]))?["capture"].is_null());
    Ok(())
}

#[test]
fn write_to_a_file_without_overwriting() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("bonk-diag-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let with_file = DiagnoseArgs {
        output: Some(path.clone()),
        include_serials: false,
        capture: false,
    };
    let mut out = Vec::new();
    run(&with_file, &env(), &Ok(vec![disk()]), None, &mut out)?;
    assert!(String::from_utf8(out)?.starts_with("Report written to "));
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    assert_eq!(written["schema_version"], 1);
    let second = run(&with_file, &env(), &Ok(vec![]), None, &mut Vec::new());
    assert!(second.is_err_and(|e| e.kind() == io::ErrorKind::AlreadyExists));
    std::fs::remove_file(&path)?;
    Ok(())
}
