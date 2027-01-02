// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used)]

use std::fs;
use std::process::{Command, Output};

use bonk_core::udf::testing::build;

mod support;

use support::Scratch;

fn bonk(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bonk"))
        .args(args)
        .output()
        .expect("bonk launch")
}

fn loader(machine: u16) -> Vec<u8> {
    let mut file = vec![0u8; 1024];
    file[..2].copy_from_slice(b"MZ");
    file[0x3C] = 0x40;
    file[0x40..0x44].copy_from_slice(b"PE\0\0");
    file[0x44..0x46].copy_from_slice(&machine.to_le_bytes());
    file[0x44 + 20..0x44 + 22].copy_from_slice(&0x20Bu16.to_le_bytes());
    file
}

fn windows_iso(machine: u16) -> Vec<u8> {
    windows_iso_with("efi/boot/bootx64.efi", machine)
}

#[test]
fn unreadable_file_tree_is_named_in_the_log() {
    const ROOT_ENTRY: usize = 301 * 2048;
    let d = Scratch::dir("bad-tree").expect("test folder");
    let (iso, key) = (d.file_arg("win.iso"), d.file_arg("key.img"));
    let mut bytes = windows_iso(0x8664);
    bytes[ROOT_ENTRY] ^= 0xFF;
    fs::write(&iso, bytes).expect("ISO write");
    let plan = bonk(&[
        "write",
        "--simulate",
        &key,
        &iso,
        "--size",
        "134217728",
        "--dry-run",
    ]);
    let errors = String::from_utf8_lossy(&plan.stderr);
    assert!(
        errors.contains("UDF unreadable: file entry expected"),
        "{errors}"
    );
}

fn windows_iso_with(loader_path: &str, machine: u16) -> Vec<u8> {
    let content: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
    build(&[
        (loader_path, &loader(machine)),
        ("sources/install.wim", &content),
        ("A name long enough for a long entry.txt", b"content"),
        ("setup.exe", b"MZ"),
    ])
}

#[cfg(target_os = "linux")]
fn volume_of(folder: &Scratch, image: &str) -> String {
    let bytes = fs::read(image).expect("image read");
    let path = folder.file_arg("volume.fat");
    fs::write(&path, &bytes[1 << 20..]).expect("volume write");
    path
}

#[cfg(target_os = "linux")]
#[test]
fn auto_recognizes_a_windows_iso_and_announces_extraction() {
    let d = Scratch::dir("auto-plan").expect("test folder");
    let (iso, key) = (d.file_arg("win.iso"), d.file_arg("key.img"));
    fs::write(&iso, windows_iso(0x8664)).expect("ISO write");
    let plan = bonk(&[
        "write",
        "--simulate",
        &key,
        &iso,
        "--size",
        "134217728",
        "--dry-run",
    ]);
    let text = String::from_utf8_lossy(&plan.stdout);
    assert!(plan.status.success(), "{text}");
    assert!(text.contains("extraction, 4 files"), "{text}");
    assert!(text.contains("unsigned loader"), "{text}");
    assert!(!std::path::Path::new(&key).exists());
}

#[cfg(target_os = "linux")]
#[test]
fn auto_writes_a_valid_fat32_volume() {
    if !support::tool_available("fsck.vfat") {
        return;
    }
    let d = Scratch::dir("auto").expect("test folder");
    let (iso, key) = (d.file_arg("win.iso"), d.file_arg("key.img"));
    fs::write(&iso, windows_iso(0x8664)).expect("ISO write");
    let done = bonk(&[
        "write",
        "--simulate",
        &key,
        &iso,
        "--size",
        "134217728",
        "--yes",
        "--progress",
        "none",
        "--json",
    ]);
    let text = String::from_utf8_lossy(&done.stdout);
    assert!(
        done.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(value["verify"]["files"], 4);
    assert_eq!(value["extraction"]["signer"], "unsigned");
    assert_eq!(
        value["extraction"]["architectures"],
        serde_json::json!(["x86_64"])
    );
    assert!(value["gpt_repair"].is_null());
    let check = Command::new("fsck.vfat")
        .args(["-n", &volume_of(&d, &key)])
        .output()
        .expect("fsck.vfat");
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
    let listing = String::from_utf8_lossy(&check.stdout);
    assert!(listing.contains("files"), "{listing}");
}

fn plan(d: &Scratch, iso_bytes: Vec<u8>) -> Output {
    let (iso, key) = (d.file_arg("win.iso"), d.file_arg("key.img"));
    fs::write(&iso, iso_bytes).expect("ISO write");
    bonk(&[
        "write",
        "--simulate",
        &key,
        &iso,
        "--size",
        "134217728",
        "--dry-run",
        "--json",
    ])
}

#[test]
fn arm64_or_x86_iso_is_written_with_its_architecture() {
    for (label, path, machine, arch) in [
        ("arm64", "efi/boot/bootaa64.efi", 0xAA64, "arm64"),
        ("x86", "efi/boot/bootia32.efi", 0x14C, "x86"),
    ] {
        let d = Scratch::dir(label).expect("test folder");
        let out = plan(&d, windows_iso_with(path, machine));
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{label}: {text}");
        let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(
            value["extraction"]["architectures"],
            serde_json::json!([arch]),
            "{text}"
        );
    }
}

#[test]
fn loader_lying_about_its_chip_stays_refused() {
    let d = Scratch::dir("lie").expect("test folder");
    let iso = d.file_arg("lie.iso");
    fs::write(&iso, windows_iso_with("efi/boot/bootaa64.efi", 0x8664)).expect("write");
    let forced = bonk(&[
        "write",
        "--simulate",
        &d.file_arg("key.img"),
        &iso,
        "--size",
        "134217728",
        "--dry-run",
        "--mode",
        "extract",
    ]);
    assert_eq!(forced.status.code(), Some(6));
    assert!(String::from_utf8_lossy(&forced.stderr).contains("E3006"));
}

#[test]
fn target_too_small_is_refused_without_writing() {
    let d = Scratch::dir("petite").expect("test folder");
    let (iso, key) = (d.file_arg("win.iso"), d.file_arg("key.img"));
    fs::write(&iso, windows_iso(0x8664)).expect("ISO write");
    let out = bonk(&[
        "write",
        "--simulate",
        &key,
        &iso,
        "--size",
        "1048576",
        "--yes",
        "--progress",
        "none",
    ]);
    assert_eq!(out.status.code(), Some(6));
    assert!(String::from_utf8_lossy(&out.stderr).contains("E3003"));
}

fn windows_iso_bios(loader_path: &str, machine: u16) -> Vec<u8> {
    let bootmgr: Vec<u8> = (0..50_000u32).map(|i| (i * 7) as u8).collect();
    let content: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
    build(&[
        (loader_path, &loader(machine)),
        ("bootmgr", &bootmgr),
        ("sources/install.wim", &content),
    ])
}

#[test]
fn mbr_table_carries_bios_code_and_bootmgr_keeps_its_short_name() {
    let d = Scratch::dir("bios").expect("test folder");
    let (iso, key) = (d.file_arg("win.iso"), d.file_arg("key.img"));
    fs::write(&iso, windows_iso_bios("efi/boot/bootx64.efi", 0x8664)).expect("ISO write");
    let write = |table: &str, extra: &[&str]| {
        let mut args = vec![
            "write",
            "--simulate",
            &key,
            &iso,
            "--size",
            "134217728",
            "--table",
            table,
        ];
        args.extend_from_slice(extra);
        bonk(&args)
    };

    let gpt = write("gpt", &["--dry-run"]);
    let text = String::from_utf8_lossy(&gpt.stdout);
    assert!(text.contains("BIOS boot: no, GPT table"), "{text}");

    let done = write("mbr", &["--yes", "--progress", "none", "--json"]);
    let text = String::from_utf8_lossy(&done.stdout);
    assert!(
        done.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(
        value["extraction"]["firmware"],
        serde_json::json!(["uefi", "bios"])
    );

    let bytes = fs::read(&key).expect("key read");
    assert_eq!(&bytes[..440], &bonk_core::boot::MBR[..]);
    assert_eq!(bytes[446], 0x80);
    let volume = &bytes[1 << 20..];
    assert_eq!(&volume[90..510], &bonk_core::boot::VBR[90..510]);
    let stage2 = bonk_core::boot::STAGE2_SECTOR as usize * 512;
    assert_eq!(&volume[stage2..stage2 + 4096], &bonk_core::boot::STAGE2[..]);
    let short = volume
        .as_chunks::<32>()
        .0
        .iter()
        .any(|entry| &entry[..11] == b"BOOTMGR    " && entry[11] & 0x18 == 0);
    assert!(short, "short BOOTMGR entry missing");
}

#[test]
fn iso_without_x86_bootmgr_stays_uefi_only() {
    let d = Scratch::dir("arm-bios").expect("test folder");
    let (iso, key) = (d.file_arg("win.iso"), d.file_arg("key.img"));
    fs::write(&iso, windows_iso_bios("efi/boot/bootaa64.efi", 0xAA64)).expect("write");
    let out = bonk(&[
        "write",
        "--simulate",
        &key,
        &iso,
        "--size",
        "134217728",
        "--table",
        "mbr",
        "--dry-run",
        "--json",
    ]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(value["extraction"]["firmware"], serde_json::json!(["uefi"]));
}

#[test]
fn windows_key_uses_mbr_by_default() {
    let d = Scratch::dir("default").expect("test folder");
    let out = plan(&d, windows_iso_bios("efi/boot/bootx64.efi", 0x8664));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(value["extraction"]["table"], "mbr");
    assert_eq!(
        value["extraction"]["firmware"],
        serde_json::json!(["uefi", "bios"])
    );
}

#[test]
fn windows_pe_iso_is_written_by_extraction() {
    let d = Scratch::dir("winpe").expect("test folder");
    let (iso, key) = (d.file_arg("pe.iso"), d.file_arg("key.img"));
    let content: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
    let pe = build(&[
        ("efi/boot/bootx64.efi", &loader(0x8664)),
        ("sources/boot.wim", &content),
        ("bootmgr", b"bootmgr"),
    ]);
    fs::write(&iso, pe).expect("ISO write");
    let plan = bonk(&[
        "write",
        "--simulate",
        &key,
        &iso,
        "--size",
        "134217728",
        "--dry-run",
    ]);
    let text = String::from_utf8_lossy(&plan.stdout);
    assert!(
        plan.status.success(),
        "{text}{}",
        String::from_utf8_lossy(&plan.stderr)
    );
    assert!(text.contains("extraction, 3 files"), "{text}");
    let without_wim = build(&[
        ("efi/boot/bootx64.efi", &loader(0x8664)),
        ("readme.txt", b"x"),
    ]);
    fs::write(&iso, without_wim).expect("ISO write");
    let refusal = bonk(&[
        "write",
        "--simulate",
        &key,
        &iso,
        "--size",
        "134217728",
        "--dry-run",
    ]);
    assert!(
        !refusal.status.success(),
        "{}",
        String::from_utf8_lossy(&refusal.stdout)
    );
}

#[test]
fn a_windows_iso_is_hashed_once_before_and_once_after_the_copy() {
    let d = Scratch::dir("hashed-around").expect("test folder");
    let (iso, key) = (d.file_arg("win.iso"), d.file_arg("key.img"));
    fs::write(&iso, windows_iso(0x8664)).expect("ISO write");
    let hashed = bonk(&["hash", &iso, "--json"]);
    let sums: serde_json::Value = serde_json::from_slice(&hashed.stdout).expect("JSON");
    let sha256 = sums["sha256"].as_str().expect("SHA-256").to_owned();
    let run = |sha256: &str, last: &str| {
        bonk(&[
            "write",
            "--simulate",
            &key,
            &iso,
            "--size",
            "134217728",
            "--sha256",
            sha256,
            "--progress",
            "json",
            last,
        ])
    };
    let done = run(&sha256, "--yes");
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let ended: Vec<String> = [&done.stdout[..], &done.stderr[..]]
        .concat()
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
        .filter(|line| line["bytes_total"].is_u64() && line["bytes_done"] == line["bytes_total"])
        .filter_map(|line| line["phase"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(ended, ["source", "write", "verify", "source"]);
    fs::remove_file(&key).expect("key removed");
    for last in ["--yes", "--dry-run"] {
        let refused = run(&"0".repeat(64), last);
        assert_eq!(refused.status.code(), Some(6), "{last}");
        assert!(!std::path::Path::new(&key).exists());
    }
}
