// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::block::BlockDevice;
use crate::format::NewFile;
use crate::format::exfat::read::Reader;
use crate::format::table::{self, TableKind};
use crate::format::{Filesystem, FormatError, Ids, exfat, fat32};
use crate::partition::{ESP_GUID_TEXT, Severity, inspect};

use super::*;
use crate::block::MemoryDevice;
use crate::format::exfat::tree;
use crate::read_at::read_range;

mod families;

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;

fn ids() -> Ids {
    Ids::from_seed(b"vault")
}

fn bios_grub() -> BiosGrub {
    let mut boot = vec![0xEB; 512];
    boot[510..].copy_from_slice(&[0x55, 0xAA]);
    let mut core = vec![0xC0; 3 * 512];
    core[400..512].fill(0);
    BiosGrub { boot, core }
}

fn boot_with(efi: &[u8]) -> Result<VaultBoot, FormatError> {
    Ok(VaultBoot {
        files: boot_files(&[("x86_64", efi.to_vec())], &default_families())?,
        bios: Some(bios_grub()),
    })
}

fn boot() -> VaultBoot {
    let boot = boot_with(&b"MZ grub x86_64".repeat(1000));
    assert!(boot.is_ok(), "{boot:?}");
    boot.unwrap_or_default()
}

fn init(dev: &mut MemoryDevice, table: TableKind) -> Result<VaultPlan, FormatError> {
    let plan = plan(dev.size(), dev.block_size(), table)?;
    write_table(dev, &plan, &ids())?;
    write_volumes(dev, &plan, &ids(), &boot())?;
    Ok(plan)
}

#[test]
fn ubuntu_iso_leaves_its_slot_and_removal_erases_it() -> Result<(), FormatError> {
    let mut dev = MemoryDevice::new(256 << 20, 512)?;
    let plan = init(&mut dev, TableKind::Mbr)?;
    let data: Vec<u8> = (0..1_000_000u32).map(|i| (i % 251) as u8).collect();
    let added = add_image(
        &mut dev,
        &plan,
        "ubuntu.iso",
        data.len() as u64,
        true,
        &mut data.as_slice(),
        &mut |_| true,
    )?;
    let names: Vec<String> = images(&dev, &plan)?.into_iter().map(|f| f.path).collect();
    assert_eq!(names, ["ubuntu.iso"]);
    let span = vault_span(&plan);
    let reader = Reader::open(&dev, span.first_lba, span.sectors)?;
    let all: Vec<String> = reader.files()?.into_iter().map(|f| f.path).collect();
    assert_eq!(all, ["ubuntu.iso", "ubuntu.iso.bonk"]);
    let start = plan.vault.first_lba * 512 + added.volume_offset;
    assert_eq!(read_range(&dev, start, data.len() as u64)?, data);
    assert_eq!(
        location_file(added.volume_offset),
        format!("set bonk_offset={}\n", added.volume_offset).into_bytes()
    );
    remove_image(&mut dev, &plan, "ubuntu.iso")?;
    let reader = Reader::open(&dev, span.first_lba, span.sectors)?;
    assert!(reader.files()?.is_empty());
    add_image(
        &mut dev,
        &plan,
        "arch.iso",
        3,
        false,
        &mut &b"iso"[..],
        &mut |_| true,
    )?;
    let reader = Reader::open(&dev, span.first_lba, span.sectors)?;
    assert_eq!(reader.files()?.len(), 1);
    Ok(())
}

fn added_with_its_place(
    dev: &mut MemoryDevice,
    plan: &VaultPlan,
) -> Result<crate::format::exfat::edit::Added, FormatError> {
    let data = vec![9u8; 100_000];
    add_image(
        dev,
        plan,
        "ubuntu.iso",
        data.len() as u64,
        true,
        &mut data.as_slice(),
        &mut |_| true,
    )
}

fn small(dev: &mut MemoryDevice, plan: &VaultPlan, name: &str) -> Result<(), FormatError> {
    add_image(dev, plan, name, 4, false, &mut &b"left"[..], &mut |_| true).map(drop)
}

#[test]
fn an_image_whose_place_cannot_be_recorded_is_taken_off() -> Result<(), FormatError> {
    let mut dev = MemoryDevice::new(256 << 20, 512)?;
    let plan = init(&mut dev, TableKind::Mbr)?;
    let mut count = 0;
    while small(&mut dev, &plan, &format!("filler-{count}")).is_ok() {
        count += 1;
    }
    remove_image(&mut dev, &plan, &format!("filler-{}", count - 1))?;
    assert!(matches!(
        added_with_its_place(&mut dev, &plan),
        Err(FormatError::TooLarge(what)) if what.starts_with("ubuntu.iso.bonk")
    ));
    assert!(images(&dev, &plan)?.is_empty());
    remove_image(&mut dev, &plan, "filler-0")?;
    added_with_its_place(&mut dev, &plan)?;
    Ok(())
}

#[test]
fn a_place_left_by_an_image_deleted_elsewhere_is_replaced() -> Result<(), FormatError> {
    let mut dev = MemoryDevice::new(256 << 20, 512)?;
    let plan = init(&mut dev, TableKind::Mbr)?;
    small(&mut dev, &plan, "ubuntu.iso.bonk")?;
    let added = added_with_its_place(&mut dev, &plan)?;
    verify_image(&dev, &plan, &added, true, &mut |_| true)?;
    assert!(matches!(
        added_with_its_place(&mut dev, &plan),
        Err(FormatError::Name(_))
    ));
    verify_image(&dev, &plan, &added, true, &mut |_| true)
}

#[test]
fn the_recorded_place_of_an_image_is_read_back() -> Result<(), FormatError> {
    let mut dev = MemoryDevice::new(256 << 20, 512)?;
    let plan = init(&mut dev, TableKind::Mbr)?;
    let added = added_with_its_place(&mut dev, &plan)?;
    let verified = |dev: &MemoryDevice| verify_image(dev, &plan, &added, true, &mut |_| true);
    verified(&dev)?;
    let span = vault_span(&plan);
    crate::format::exfat::edit::remove_file(&mut dev, span, "ubuntu.iso.bonk")?;
    assert!(verified(&dev).is_err());
    let elsewhere = location_file(added.volume_offset + 1);
    add_image(
        &mut dev,
        &plan,
        "ubuntu.iso.bonk",
        elsewhere.len() as u64,
        false,
        &mut elsewhere.as_slice(),
        &mut |_| true,
    )?;
    assert!(matches!(verified(&dev), Err(FormatError::Mismatch(_))));
    Ok(())
}

#[test]
fn updating_the_boot_keeps_the_isos() -> Result<(), FormatError> {
    let mut dev = MemoryDevice::new(256 << 20, 512)?;
    let plan = init(&mut dev, TableKind::Gpt)?;
    let data: Vec<u8> = (0..2_000_000u32).map(|i| (i % 253) as u8).collect();
    let added = add_image(
        &mut dev,
        &plan,
        "debian-live.iso",
        data.len() as u64,
        false,
        &mut data.as_slice(),
        &mut |_| true,
    )?;
    assert!(boot_matches(&dev, &plan, &boot())?);
    let newer = boot_with(&b"MZ grub x86_64, next version".repeat(2000))?;
    assert!(!boot_matches(&dev, &plan, &newer)?);
    let without_bios = VaultBoot {
        bios: None,
        ..boot()
    };
    assert!(boot_matches(&dev, &plan, &without_bios)?);

    let ids = Ids::from_seed(b"update");
    write_boot(&mut dev, &plan, &ids, &newer)?;
    verify_boot(&dev, &plan, &ids, &newer)?;
    assert!(boot_matches(&dev, &plan, &newer)?);
    assert_eq!(detect(&dev)?, Some(plan));
    let names: Vec<String> = images(&dev, &plan)?.into_iter().map(|f| f.path).collect();
    assert_eq!(names, ["debian-live.iso"]);
    verify_image(&dev, &plan, &added, false, &mut |_| true)?;
    Ok(())
}

#[test]
fn mbr_plan_exfat_first_then_64_mib_esp_at_the_end() -> Result<(), FormatError> {
    let plan = plan(GIB, 512, TableKind::Mbr)?;
    assert_eq!(plan.vault.first_lba, 2048);
    assert_eq!(plan.efi.last_lba, GIB / 512 - 1);
    assert_eq!(plan.efi.sectors() * 512, 64 * MIB);
    assert_eq!(plan.vault.last_lba + 1, plan.efi.first_lba);
    assert_eq!(plan.efi.first_lba % 2048, 0);
    Ok(())
}

#[test]
fn gpt_plan_leaves_room_for_the_backup_table() -> Result<(), FormatError> {
    let plan = plan(GIB, 512, TableKind::Gpt)?;
    assert_eq!(plan.efi.last_lba, GIB / 512 - 34);
    assert!(plan.efi.sectors() * 512 >= 64 * MIB);
    Ok(())
}

#[test]
fn esp_grown_on_4_kib_sectors() -> Result<(), FormatError> {
    let plan = plan(2 * GIB, 4096, TableKind::Mbr)?;
    let bytes = plan.efi.sectors() * 4096;
    assert!(bytes > 256 * MIB && bytes < 300 * MIB, "{bytes}");
    assert!(fat32::geometry(plan.efi.sectors(), 4096).is_ok());
    Ok(())
}

#[test]
fn refuses_too_small_and_mbr_too_large() {
    assert!(matches!(
        plan(100 * MIB, 512, TableKind::Mbr),
        Err(FormatError::TooSmall(_))
    ));
    assert!(matches!(
        plan(4 << 40, 512, TableKind::Mbr),
        Err(FormatError::TooLarge(_))
    ));
    assert!(plan(4 << 40, 512, TableKind::Gpt).is_ok());
}

#[test]
fn written_read_back_and_recognized_in_mbr_and_gpt() -> Result<(), Box<dyn std::error::Error>> {
    for table in TableKind::ALL {
        let mut dev = MemoryDevice::new(256 * MIB, 512)?;
        let plan = init(&mut dev, table)?;
        verify(&dev, &plan, &ids(), &boot())?;
        assert_eq!(detect(&dev)?, Some(plan));
        assert!(images(&dev, &plan)?.is_empty());
        let layout = inspect(&dev)?;
        assert!(
            layout
                .findings
                .iter()
                .all(|finding| finding.severity == Severity::Info),
            "{:?}",
            layout.findings
        );
    }
    Ok(())
}

#[test]
fn partition_types_and_names() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::new(256 * MIB, 512)?;
    init(&mut dev, TableKind::Gpt)?;
    let gpt = inspect(&dev)?.gpt.ok_or("no GPT")?;
    assert_eq!(gpt.entries[0].name, "BonkVault");
    assert_eq!(gpt.entries[1].name, "BonkEFI");
    assert_eq!(gpt.entries[1].type_guid, ESP_GUID_TEXT);
    let mut dev = MemoryDevice::new(256 * MIB, 512)?;
    init(&mut dev, TableKind::Mbr)?;
    let mbr = inspect(&dev)?.mbr.ok_or("no MBR")?;
    let kinds: Vec<u8> = mbr.entries.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [0x07, 0xEF]);
    let active: Vec<bool> = mbr.entries.iter().map(|e| e.bootable).collect();
    assert_eq!(active, [true, false]);
    Ok(())
}

#[test]
fn formatted_key_is_not_a_vault() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::new(256 * MIB, 512)?;
    let part = table::write_table(
        &mut dev,
        TableKind::Mbr,
        Filesystem::Exfat,
        Some(VAULT_LABEL),
        &ids(),
        false,
    )?;
    exfat::write(
        &mut dev,
        &exfat::Volume {
            first_lba: part.first_lba,
            sectors: part.sectors(),
            label: Some(VAULT_LABEL),
            volume_id: 1,
        },
    )?;
    assert_eq!(detect(&dev)?, None);
    assert_eq!(detect(&MemoryDevice::new(8 * MIB, 512)?)?, None);
    Ok(())
}

#[test]
fn lists_isos_without_the_other_files() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::new(256 * MIB, 512)?;
    let plan = init(&mut dev, TableKind::Mbr)?;
    let volume = exfat_volume(&plan, &ids());
    let layout = tree::layout(
        &volume,
        512,
        &[
            NewFile::new("debian-13.iso", 4 * MIB),
            NewFile::new("Linux/Fedora.ISO", MIB),
            NewFile::new("Linux/readme.txt", 10),
        ],
        &[],
    )?;
    layout.write_structures(&mut dev)?;
    layout.finish(&mut dev, &volume)?;
    assert_eq!(detect(&dev)?, Some(plan));
    let found: Vec<String> = images(&dev, &plan)?.into_iter().map(|f| f.path).collect();
    assert_eq!(found, ["Linux/Fedora.ISO", "debian-13.iso"]);
    Ok(())
}

#[test]
fn boot_files_carry_the_uefi_names_and_the_menu() -> Result<(), FormatError> {
    let files = boot_files(
        &[
            ("x86_64", vec![1]),
            ("aarch64", vec![2]),
            ("riscv64", vec![3]),
        ],
        &default_families(),
    )?;
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "EFI/BOOT/BOOTX64.EFI",
            "EFI/BOOT/BOOTAA64.EFI",
            "EFI/BOOT/BOOTRISCV64.EFI",
            "bonk/grub.cfg",
            "bonk/families.json",
            "bonk/casper/20iso_scan",
            "bonk/udev/99-bonk-vault-iso.rules"
        ]
    );
    assert!(VAULT_ISO_RULE.contains(&format!("ENV{{ID_FS_LABEL}}==\"{VAULT_LABEL}\"")));
    assert!(VAULT_ISO_RULE.contains("IMPORT{cmdline}=\"bonk.offset\""));
    let bound = VAULT_ISO_RULE.find("losetup");
    let probed = VAULT_ISO_RULE
        .find("udevadm trigger --action=change --subsystem-match=block --sysname-match=loop*");
    assert!(
        matches!((bound, probed), (Some(b), Some(p)) if b < p),
        "{VAULT_ISO_RULE}"
    );
    let menu = menu(&default_families());
    assert!(menu.contains("bonk.offset=$bonk_offset"));
    for (path, _) in INITRD_SCRIPTS {
        let beside_menu = path.trim_start_matches("bonk/");
        assert!(
            menu.contains(&format!(":$bonk_dir/{beside_menu}")),
            "{path}"
        );
    }
    assert!(files[3].data.starts_with(b"set timeout="));
    assert!(matches!(
        boot_files(&[("mips", vec![])], &default_families()),
        Err(FormatError::Unsupported(_))
    ));
    Ok(())
}

#[test]
fn changed_grub_byte_fails_the_read_back() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::new(256 * MIB, 512)?;
    let plan = init(&mut dev, TableKind::Mbr)?;
    let mut other = boot();
    other.files[0].data[10] ^= 1;
    assert!(verify(&dev, &plan, &ids(), &other).is_err());
    let mut other = boot();
    if let Some(grub) = &mut other.bios {
        grub.core[600] ^= 1;
    }
    assert!(verify(&dev, &plan, &ids(), &other).is_err());
    verify(&dev, &plan, &ids(), &boot())?;
    Ok(())
}

#[test]
fn plan_for_another_disk_writes_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::new(256 * MIB, 512)?;
    let other = plan(GIB, 512, TableKind::Mbr)?;
    assert!(matches!(
        write_table(&mut dev, &other, &ids()),
        Err(FormatError::Mismatch(_))
    ));
    assert!(dev.as_bytes().iter().all(|b| *b == 0));
    Ok(())
}

#[test]
fn vault_keeps_the_families_of_its_menu() -> Result<(), Box<dyn std::error::Error>> {
    let mut families = default_families();
    families.retain(|family| family.id != "arch");
    let ids_of =
        |families: &[VaultFamily]| families.iter().map(|f| f.id.clone()).collect::<Vec<_>>();
    for (written, expected) in [
        (true, ids_of(&families)),
        (false, ids_of(&default_families())),
    ] {
        let mut dev = MemoryDevice::new(256 * MIB, 512)?;
        let plan = plan(dev.size(), dev.block_size(), TableKind::Gpt)?;
        write_table(&mut dev, &plan, &ids())?;
        let mut files = boot_files(&[("x86_64", b"MZ grub".repeat(100))], &families)?;
        if !written {
            files.retain(|file| file.path != FAMILIES_PATH);
        }
        let boot = VaultBoot { files, bios: None };
        write_volumes(&mut dev, &plan, &ids(), &boot)?;
        assert_eq!(ids_of(&vault_families(&dev, &plan)), expected, "{written}");
    }
    Ok(())
}

#[test]
fn image_read_by_offsets_gives_its_family_or_nothing() -> std::io::Result<()> {
    use crate::iso9660::testing::image;
    use crate::read_at::ReadAt;
    struct Broken;
    impl ReadAt for Broken {
        fn read_exact_at(&self, _: u64, _: &mut [u8]) -> std::io::Result<()> {
            Err(std::io::Error::other("network"))
        }
    }
    let families = default_families();
    let live = image("X", &[("live/vmlinuz", 1), ("live/initrd.img", 1)]);
    assert_eq!(
        vault_match(&live[..], live.len() as u64, &families)?,
        Some(VaultMatch {
            family: "debian_live".to_owned(),
            name: "Debian live".to_owned(),
            arch: IsoArch::X86_64,
        })
    );
    let other = image("X", &[("boot/kernel", 1)]);
    assert_eq!(
        vault_match(&other[..], other.len() as u64, &families)?,
        None
    );
    for not_iso in [vec![0u8; 64 << 10], vec![0u8; 100]] {
        assert_eq!(
            vault_match(&not_iso[..], not_iso.len() as u64, &families)?,
            None
        );
    }
    assert!(vault_match(&Broken, 1 << 20, &families).is_err());
    Ok(())
}

#[test]
fn unfitting_label_lets_the_next_family_try() -> std::io::Result<()> {
    use crate::iso9660::{Iso, testing::image};
    use std::io::Cursor;
    let mut families = default_families();
    let mut installer = families
        .iter()
        .find(|family| family.id == "fedora_live")
        .cloned()
        .ok_or_else(|| std::io::Error::other("fedora_live"))?;
    installer.id = "kiwi_installer".to_owned();
    installer.label_prefix = Some("Kiwi-".to_owned());
    families.push(installer);
    let kiwi = [
        ("boot/x86_64/loader/linux", 1),
        ("boot/x86_64/loader/initrd", 1),
    ];
    let family = |label: &str| {
        iso_kind(&mut Iso::open(Cursor::new(image(label, &kiwi)))?, &families)
            .map(|kind| kind.map(|kind| kind.family.id))
    };
    assert_eq!(family("Fedora-WS-Live-44")?, Some("fedora_live".to_owned()));
    assert_eq!(family("Kiwi-Test")?, Some("kiwi_installer".to_owned()));
    assert_eq!(
        family("Install-Leap-16.0-x86_64")?,
        Some("agama".to_owned())
    );
    assert_eq!(family("openSUSE-Live")?, None);
    Ok(())
}

#[test]
fn texts_written_to_the_vault_have_only_lf_line_ends() {
    let files = boot().files;
    let texts = files
        .iter()
        .filter(|file| !file.path.starts_with("EFI/BOOT/BOOT"))
        .map(|file| {
            (
                file.path.as_str(),
                String::from_utf8_lossy(&file.data).into_owned(),
            )
        });
    for (path, text) in texts.chain(INITRD_SCRIPTS.map(|(path, text)| (path, text.to_owned()))) {
        assert!(!text.contains('\r'), "{path} contains a carriage return");
    }
}
