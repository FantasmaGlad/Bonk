#![allow(clippy::expect_used)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use bonk_core::udf::testing::build;

mod support;

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("bonk-win-{}-{label}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("test folder");
        Self(path)
    }
    fn file(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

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
fn volume_of(folder: &TempDir, image: &str) -> String {
    let bytes = fs::read(image).expect("image read");
    let path = folder.file("volume.fat");
    fs::write(&path, &bytes[1 << 20..]).expect("volume write");
    path
}

// `fsck.vfat` exists in CI on Linux only.
#[cfg(target_os = "linux")]
#[test]
fn auto_recognizes_a_windows_iso_and_announces_extraction() {
    let d = TempDir::new("auto-plan");
    let (iso, key) = (d.file("win.iso"), d.file("key.img"));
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
    assert!(!PathBuf::from(&key).exists());
}

#[cfg(target_os = "linux")]
#[test]
fn auto_writes_a_valid_fat32_volume() {
    if !support::tool_available("fsck.vfat") {
        return;
    }
    let d = TempDir::new("auto");
    let (iso, key) = (d.file("win.iso"), d.file("key.img"));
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

fn plan(d: &TempDir, iso_bytes: Vec<u8>) -> Output {
    let (iso, key) = (d.file("win.iso"), d.file("key.img"));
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
        let d = TempDir::new(label);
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
    let d = TempDir::new("lie");
    let iso = d.file("lie.iso");
    fs::write(&iso, windows_iso_with("efi/boot/bootaa64.efi", 0x8664)).expect("write");
    let forced = bonk(&[
        "write",
        "--simulate",
        &d.file("key.img"),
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
    let d = TempDir::new("petite");
    let (iso, key) = (d.file("win.iso"), d.file("key.img"));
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
    let d = TempDir::new("bios");
    let (iso, key) = (d.file("win.iso"), d.file("key.img"));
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
    let d = TempDir::new("arm-bios");
    let (iso, key) = (d.file("win.iso"), d.file("key.img"));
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
    let d = TempDir::new("default");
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

/// A rescue compilation built on Windows PE has no installer image, only its system in `sources/boot.wim`.
#[test]
fn windows_pe_iso_is_written_by_extraction() {
    let d = TempDir::new("winpe");
    let (iso, key) = (d.file("pe.iso"), d.file("key.img"));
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
