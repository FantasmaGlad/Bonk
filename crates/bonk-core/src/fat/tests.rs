// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used)]

use super::testing::{fat32, small};
use super::*;

const LOADER: &str = "EFI/BOOT/BOOTX64.EFI";

fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 % 251) as u8).collect()
}

#[test]
fn each_fat_variant_returns_the_whole_file() {
    let data = pattern(5000);
    let files: &[(&str, &[u8])] = &[("EFI/BOOT/GRUBX64.EFI", b"grub"), (LOADER, &data)];
    let fat12 = small(Kind::Fat12, files).image;
    let fat16 = small(Kind::Fat16, files).image;
    let fat32 = fat32(files);
    for (image, kind) in [
        (&fat12, Kind::Fat12),
        (&fat16, Kind::Fat16),
        (&fat32, Kind::Fat32),
    ] {
        let fat = Fat::open(image.as_slice(), 0).expect("FAT");
        assert_eq!(fat.kind(), kind);
        assert_eq!(
            fat.read(LOADER, 1 << 20).as_deref(),
            Some(data.as_slice()),
            "{kind:?}"
        );
        assert_eq!(
            fat.read("efi/boot/grubx64.efi", 1 << 20).as_deref(),
            Some(&b"grub"[..])
        );
    }
}

#[test]
fn volume_placed_further_reads_from_its_start() {
    let mut image = vec![0u8; 4096];
    image.extend(small(Kind::Fat12, &[(LOADER, b"loader")]).image);
    let fat = Fat::open(image.as_slice(), 4096).expect("FAT");
    assert_eq!(fat.read(LOADER, 64).as_deref(), Some(&b"loader"[..]));
}

#[test]
fn long_name_in_lowercase_is_found_by_its_short_name() {
    let image = fat32(&[("efi/boot/bootx64.efi", b"loader")]);
    let fat = Fat::open(image.as_slice(), 0).expect("FAT");
    assert_eq!(fat.read(LOADER, 64).as_deref(), Some(&b"loader"[..]));
}

#[test]
fn missing_too_large_or_misnamed_file_returns_nothing() {
    let image = small(Kind::Fat16, &[(LOADER, b"loader"), ("EFI/EMPTY.TXT", b"")]).image;
    let fat = Fat::open(image.as_slice(), 0).expect("FAT");
    assert_eq!(fat.read("EFI/EMPTY.TXT", 64).as_deref(), Some(&b""[..]));
    for (path, limit) in [
        ("EFI/BOOT/BOOTAA64.EFI", 64),
        (LOADER, 5),
        ("EFI/BOOT", 64),
        ("EFI/EMPTY.TXT/X", 64),
        ("EFI/BOOT/BOOTX64.EFI.OLD", 64),
        ("", 64),
    ] {
        assert_eq!(fat.read(path, limit), None, "{path}");
    }
}

#[test]
fn chain_looping_or_leaving_the_volume_is_refused() {
    let data = pattern(2000);
    for next in [0x004, 0x003, 0xFF7, 0x000, 0x0FF0] {
        let mut fat = small(Kind::Fat12, &[(LOADER, &data)]);
        fat.set_fat(5, next);
        let image = fat.image;
        let reader = Fat::open(image.as_slice(), 0).expect("FAT");
        assert_eq!(reader.read(LOADER, 1 << 20), None, "{next:#x}");
    }
}

#[test]
fn what_is_not_fat_does_not_open() {
    let good = small(Kind::Fat12, &[(LOADER, b"loader")]);
    let mut unsigned = good.image.clone();
    unsigned[510] = 0;
    let mut no_cluster = good.image.clone();
    no_cluster[13] = 3;
    for image in [vec![0u8; 512], unsigned, no_cluster] {
        assert!(Fat::open(image.as_slice(), 0).is_none());
    }
    let cut = &good.image[..good.fat_offset() * 2];
    let fat = Fat::open(cut, 0).expect("boot sector alone");
    assert_eq!(fat.read(LOADER, 64), None);
}

#[test]
fn long_name_reads_across_entries_and_ignores_case() {
    let image = fat32(&[
        ("bonk/families.json", b"[]"),
        ("bonk/a-name-much-longer-than-thirteen.json", b"long"),
    ]);
    let fat = Fat::open(image.as_slice(), 0).expect("FAT");
    assert_eq!(
        fat.read("bonk/families.json", 64).as_deref(),
        Some(&b"[]"[..])
    );
    assert_eq!(
        fat.read("BONK/Families.JSON", 64).as_deref(),
        Some(&b"[]"[..])
    );
    assert_eq!(
        fat.read("bonk/a-name-much-longer-than-thirteen.json", 64)
            .as_deref(),
        Some(&b"long"[..])
    );
    assert_eq!(fat.read("bonk/a-name-much-longer-than-thirteen", 64), None);
}

#[test]
fn short_only_names_with_punctuation_are_found() {
    let files: &[(&str, &[u8])] = &[("EFI/GRUB-X.CFG", b"menu"), ("EFI/A~1$!.TXT", b"x")];
    for image in [fat32(files), small(Kind::Fat16, files).image] {
        let fat = Fat::open(image.as_slice(), 0).expect("FAT");
        assert_eq!(
            fat.read("efi/grub-x.cfg", 64).as_deref(),
            Some(&b"menu"[..])
        );
        assert_eq!(fat.read("EFI/A~1$!.TXT", 64).as_deref(), Some(&b"x"[..]));
    }
}
