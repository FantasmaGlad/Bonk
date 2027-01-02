// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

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
        "Secure Boot (x86_64): loader whose certificate names {}",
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

#[test]
fn an_image_stopped_while_it_is_read_back_is_already_whole() {
    use bonk_core::write::{Control, Phase};
    use bonk_ops::errors::Code;
    use bonk_ops::job::{Deps, WriteMode};

    let iso = bonk_core::hybrid::testing::dvd_iso(128);
    let mbr = bonk_core::hybrid::hybrid_mbr(iso.as_slice()).expect("MBR");
    let gpt = gpt_image();
    for (image, mode) in [(iso, WriteMode::Hybrid), (gpt, WriteMode::Auto)] {
        let source = TempSource::from_bytes("stopped-reading-back", &image);
        let scenario = Scenario::new();
        let (enumerate, io) = (scenario.enumerate(), scenario.io());
        let deps = Deps {
            enumerate: &enumerate,
            io: &io,
        };
        let job = super::stopped::disk_job(&source, mode);
        let stopped = bonk_ops::job::write(&job, &deps, &mut |p| match p.phase {
            Phase::Verify => Control::Cancel,
            _ => Control::Continue,
        });
        assert_eq!(stopped.err().map(|e| e.code), Some(Code::Cancelled));
        if mode == WriteMode::Hybrid {
            assert_eq!(scenario.written(512), mbr, "the first sector");
        } else {
            let layout = bonk_core::partition::inspect(&scenario.device).expect("table");
            assert!(!bonk_core::repair::needs_repair(&layout), "{layout:?}");
        }
    }
}

fn gpt_image() -> Vec<u8> {
    use bonk_core::format::table::{TableKind, write_table};
    use bonk_core::format::{Filesystem, Ids};
    let mut image = MemoryDevice::new(8 << 20, 512).expect("geometry");
    let ids = Ids::from_seed(b"stopped");
    write_table(
        &mut image,
        TableKind::Gpt,
        Filesystem::Fat32,
        None,
        &ids,
        false,
    )
    .expect("table");
    image.as_bytes().to_vec()
}

#[test]
fn a_repaired_table_passes_the_read_back() {
    let source = TempSource::from_bytes("repaired-read-back", &gpt_image());
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&["write", "usb-a", &source.arg(), "--yes", "--json"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let done: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert!(!done["gpt_repair"].is_null() && !done["verify"].is_null());
    let layout = bonk_core::partition::inspect(&scenario.device).expect("table");
    assert!(!bonk_core::repair::needs_repair(&layout), "{layout:?}");
}

#[test]
fn a_failed_repair_is_told_even_when_the_read_back_is_stopped() {
    use bonk_core::write::{Control, Phase};
    use bonk_ops::errors::Code;
    use bonk_ops::job::{Deps, WriteMode};
    let image = gpt_image();
    let source = TempSource::from_bytes("failed-repair", &image);
    for at in [None, Some(Phase::Verify)] {
        let mut scenario = Scenario::new();
        scenario.faults.unplugged_after = Some(image.len() as u64);
        let (enumerate, io) = (scenario.enumerate(), scenario.io());
        let deps = Deps {
            enumerate: &enumerate,
            io: &io,
        };
        let job = super::stopped::disk_job(&source, WriteMode::Auto);
        let failed = bonk_ops::job::write(&job, &deps, &mut |p| {
            if Some(p.phase) == at {
                Control::Cancel
            } else {
                Control::Continue
            }
        });
        assert_eq!(failed.err().map(|e| e.code), Some(Code::GptRepairFailed));
    }
}
