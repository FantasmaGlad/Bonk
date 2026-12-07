use super::*;

#[test]
fn full_write_in_safeguard_order() {
    let source = TempSource::new("order", 1 << 20);
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    // Unmount first, then open for writing, never the reverse; the table is reread only once the disk is
    // closed, otherwise the kernel keeps the old partition sizes.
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
    assert!(out.contains("Unmounted: /run/media/u/A"), "{out}");
    assert!(out.contains("Verification: passed"), "{out}");
}

#[test]
fn unread_table_takes_nothing_from_the_write() {
    let source = TempSource::new("table-not-reread", 1 << 20);
    let mut scenario = Scenario::new();
    scenario.rescan_fails = true;
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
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
}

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
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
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
        let (exit, out, err) = scenario.run(&[
            "write",
            "usb-a",
            &source.arg(),
            "--yes",
            "--progress",
            "none",
        ]);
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
    let (code, _, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(err.trim_end().ends_with("[E2001]"), "{err}");
    assert_eq!(scenario.log(), ["prepare:/dev/sdb", "unmount:usb-a"]);
}

#[test]
fn unmount_failure_prevents_opening() {
    let source = TempSource::new("unmount", 4096);
    let mut scenario = Scenario::new();
    scenario.unmount = Err("could not unmount /run/media/u/A: target is busy".to_owned());
    let (code, _, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
    assert_eq!(code, 1);
    assert!(
        err.contains("busy") && err.trim_end().ends_with("[E2003]"),
        "{err}"
    );
    assert_eq!(scenario.log(), ["prepare:/dev/sdb", "unmount:usb-a"]);
}

#[test]
fn insufficient_rights_at_open() {
    let source = TempSource::new("rights", 4096);
    let mut scenario = Scenario::new();
    scenario.open = Err(io::ErrorKind::PermissionDenied);
    let (code, _, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
    assert_eq!(code, 1);
    assert!(err.trim_end().ends_with("[E4004]"), "{err}");
}

#[test]
fn known_image_too_large_refused_before_unmounting() {
    let source = TempSource::new("large", DISK_SIZE + 512);
    let scenario = Scenario::new();
    let (code, _, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
    assert_eq!(code, EXIT_SOURCE);
    assert!(err.trim_end().ends_with("[E3003]"), "{err}");
    assert!(
        scenario.log().is_empty(),
        "nothing must be unmounted for an image that does not fit"
    );
}

#[test]
fn cancel_before_any_write() {
    let source = TempSource::new("cancel", 1 << 20);
    let mut scenario = Scenario::new();
    scenario.cancel = true;
    let (code, _, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
    assert_eq!(code, EXIT_CANCELLED);
    assert!(err.trim_end().ends_with("[E4003]"), "{err}");
    assert!(scenario.written(1 << 20).iter().all(|b| *b == 0));
}

#[test]
fn authorization_refusal_unmounts_nothing() {
    let source = TempSource::new("refusal", 1 << 20);
    let mut scenario = Scenario::new();
    scenario.prepare = Err("authorization cancelled".to_owned());
    let (code, _, err) = scenario.run(&["write", "usb-a", &source.arg(), "--yes"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("[E4004]"), "{err}");
    assert!(err.contains("authorization cancelled"), "{err}");
    let log = scenario.log.borrow();
    assert_eq!(*log, ["prepare:/dev/sdb"], "neither unmount nor open");
}

#[test]
fn cancelling_during_authorization_leaves_the_key_mounted() {
    let source = TempSource::new("cancel-authorization", 4096);
    let mut scenario = Scenario::new();
    scenario.cancel_on_prepare = true;
    let (code, _, _) = scenario.run(&["write", "usb-a", &source.arg(), "--yes"]);
    assert_eq!(code, EXIT_CANCELLED);
    assert_eq!(scenario.log(), ["prepare:/dev/sdb"]);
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
fn hash_covers_the_written_file_even_if_replaced_meanwhile() {
    let written = TempSource::from_bytes("trap-hash", &[0xAB; 1 << 20]);
    let expected = TempSource::new("expected-hash", 1 << 20);
    let mut reader = std::fs::File::open(&expected.0).unwrap();
    let hash = bonk_core::write::hash_stream(
        &mut reader,
        None,
        bonk_core::write::DEFAULT_CHUNK,
        &mut |_| bonk_core::write::Control::Continue,
    )
    .unwrap();
    let (from, to) = (expected.0.clone(), written.0.clone());
    let mut scenario = Scenario::new();
    scenario.on_first_enumeration = Some(Rc::new(move || {
        std::fs::rename(&from, &to).unwrap();
    }));
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &written.arg(),
        "--yes",
        "--mode",
        "raw",
        "--sha256",
        &hash,
    ]);
    assert_eq!(code, EXIT_SOURCE, "{out}\n{err}");
    assert!(err.contains("E3005"), "{err}");
    assert!(scenario.written(1 << 20).iter().all(|b| *b == 0));
}

#[test]
fn refused_flush_fails_the_write() {
    let source = TempSource::new("flush", 1 << 20);
    let mut scenario = Scenario::new();
    scenario.faults.flush = true;
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
    assert_ne!(code, 0, "{out}");
    assert!(err.contains("SYNCHRONIZE CACHE refused"), "{err}");
    assert!(err.trim_end().ends_with(']'), "error code expected: {err}");
}

#[test]
fn key_unplugged_during_write_stops_everything() {
    let source = TempSource::new("unplugged", 8 << 20);
    let mut scenario = Scenario::new();
    scenario.faults.unplugged_after = Some(4 << 20);
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ]);
    assert_ne!(code, 0, "{out}");
    assert!(
        err.contains("disappeared during the write") && err.contains("[E4001]"),
        "{err}"
    );
    assert!(err.trim_end().ends_with(']'), "error code expected: {err}");
    assert!(
        !scenario.log().iter().any(|entry| entry == "drop_cache"),
        "read back tried after unplugging: {:?}",
        scenario.log()
    );
}

#[test]
fn dvd_iso_is_written_hybrid_only_on_request() {
    let iso = bonk_core::hybrid::testing::dvd_iso(128);
    let source = TempSource::from_bytes("dvd", &iso);
    let scenario = Scenario::new();
    let write = |mode: &str| {
        scenario.run(&[
            "write",
            "usb-a",
            &source.arg(),
            "--yes",
            "--mode",
            mode,
            "--progress",
            "none",
        ])
    };
    let (code, _, err) = write("auto");
    assert_eq!(code, EXIT_SOURCE, "{err}");
    assert!(err.contains("E3006"), "{err}");
    let (code, out, err) = write("hybrid");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("Hybrid MBR"), "{out}");
    let disk = scenario.written(iso.len());
    let expected = bonk_core::hybrid::hybrid_mbr(iso.as_slice()).expect("MBR");
    assert_eq!(&disk[..512], expected.as_slice());
    assert_eq!(
        &disk[512..],
        &iso[512..],
        "the rest of the ISO as published"
    );
}

#[test]
fn efi_loader_and_secure_boot_are_reported_before_and_after_the_write() {
    use bonk_core::fat::{Kind, testing::small};
    use bonk_core::pe::{
        THIRD_PARTY_CAS,
        testing::{X86_64, name, pe},
    };
    let shim = pe(X86_64, &name(THIRD_PARTY_CAS[0]));
    let fat = small(Kind::Fat12, &[("EFI/BOOT/BOOTX64.EFI", &shim)]);
    let iso = bonk_core::hybrid::testing::dvd_iso_with_fat(&fat.image);
    let source = TempSource::from_bytes("dvd-shim", &iso);
    let scenario = Scenario::new();
    let expected = format!(
        "Secure Boot (x86_64): loader signed by {}",
        THIRD_PARTY_CAS[0]
    );
    let path = source.arg();
    let write = |extra: &[&str]| {
        let mut args = vec!["write", "usb-a", path.as_str(), "--yes", "--mode", "hybrid"];
        args.extend(extra);
        scenario.run(&args)
    };
    let (code, out, err) = write(&["--dry-run"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains(&expected), "{out}");
    let (_, json, _) = write(&["--dry-run", "--json"]);
    let plan: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    assert_eq!(plan["efi_loaders"][0]["machine"], "x86_64", "{json}");
    assert_eq!(
        plan["efi_loaders"][0]["signer"]["microsoft_uefi_ca"][0],
        THIRD_PARTY_CAS[0]
    );
    assert_eq!(plan["route"], "hybrid");
    assert!(
        out.contains("Route: written as published, then an MBR naming its EFI image"),
        "{out}"
    );
    let (code, out, err) = write(&["--progress", "none"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains(&expected), "{out}");
}

#[test]
fn bonk_info_gives_the_route_and_loader_of_an_image_without_a_disk() {
    use bonk_core::fat::{Kind, testing::small};
    use bonk_core::pe::testing::{X86_64, pe};
    let fat = small(Kind::Fat12, &[("EFI/BOOT/BOOTX64.EFI", &pe(X86_64, &[]))]);
    let dvd = TempSource::from_bytes(
        "dvd-info",
        &bonk_core::hybrid::testing::dvd_iso_with_fat(&fat.image),
    );
    let disk = TempSource::new("disk-info", 4096);
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&["info", &dvd.arg()]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    for expected in [
        "Image: ISO without disk boot",
        "Route: refused, ISO without disk boot",
        "--mode hybrid writes it: starts in UEFI only",
        "Secure Boot (x86_64): unsigned loader",
    ] {
        assert!(out.contains(expected), "{expected}: {out}");
    }
    let (_, json, _) = scenario.run(&["info", &dvd.arg(), "--json"]);
    let report: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    assert_eq!(report["route"], serde_json::Value::Null);
    assert_eq!(report["hybrid_possible"], true);
    assert_eq!(report["efi_loaders"][0]["signer"], "unsigned");
    let (code, out, _) = scenario.run(&["info", &disk.arg()]);
    assert_eq!(code, 0);
    assert!(out.contains("Route: written as is"), "{out}");
    assert!(scenario.log().is_empty(), "no disk touched");
}

#[test]
fn efi_image_past_the_first_mib_is_measured_in_the_iso() {
    use bonk_core::hybrid::testing::{FAR_EFI_BLOCK, FAR_EFI_SECTORS, dvd_iso_with_far_efi};
    let iso = dvd_iso_with_far_efi();
    assert!(FAR_EFI_BLOCK as usize * 2048 > bonk_core::analysis::HEAD_LEN);
    let source = TempSource::from_bytes("dvd-efi-far", &iso);
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--mode",
        "hybrid",
        "--progress",
        "none",
    ]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let disk = scenario.written(iso.len());
    let entry = &disk[446..462];
    assert_eq!(entry[4], 0xEF);
    assert_eq!(&entry[8..12], &(FAR_EFI_BLOCK * 4).to_le_bytes());
    assert_eq!(&entry[12..16], &FAR_EFI_SECTORS.to_le_bytes());
}

#[test]
fn iso_with_a_used_first_sector_is_not_made_hybrid() {
    let mut iso = bonk_core::hybrid::testing::dvd_iso(128);
    iso[0] = 0xEB;
    let source = TempSource::from_bytes("dvd-busy", &iso);
    let scenario = Scenario::new();
    let (code, _, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--mode",
        "hybrid",
        "--progress",
        "none",
    ]);
    assert_ne!(code, 0, "{err}");
    assert!(err.contains("first sector is not empty"), "{err}");
    assert!(
        scenario.log().is_empty(),
        "nothing open: {:?}",
        scenario.log()
    );
}
