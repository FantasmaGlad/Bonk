// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::testing::{ESP, LINUX, crowded_gpt, gpt_image};
use super::*;
use crate::block::MemoryDevice;
use crate::bytes::{put_u32, put_u64};

fn inspect_bytes(bytes: Vec<u8>) -> Result<Layout, BlockError> {
    inspect(&MemoryDevice::from_bytes(bytes, 512)?)
}

fn codes(layout: &Layout) -> Vec<&'static str> {
    layout.findings.iter().map(|f| f.code).collect()
}

#[test]
fn reference_chs_addresses() {
    for (lba, expected) in [
        (0, [0x00, 0x01, 0x00]),
        (1, [0x00, 0x02, 0x00]),
        (63, [0x01, 0x01, 0x00]),
        (2048, [0x20, 0x21, 0x00]),
        (16_065, [0x00, 0x01, 0x01]),
        (256 * 16_065, [0x00, 0x41, 0x00]),
        (1024 * 16_065 - 1, [0xFE, 0xFF, 0xFF]),
        (1024 * 16_065, CHS_PAST_LIMIT),
        (u64::MAX, CHS_PAST_LIMIT),
    ] {
        assert_eq!(chs(lba), expected, "{lba}");
    }
}

#[test]
fn crc32_reference_values() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b"a"), 0xE8B7_BE43);
}

#[test]
fn valid_gpt_without_serious_finding() -> Result<(), Box<dyn std::error::Error>> {
    let layout = inspect_bytes(gpt_image(
        4096,
        &[(2048, 2559, ESP, "EFI"), (2560, 4000, LINUX, "root")],
    ))?;
    assert_eq!(layout.logical_block_size, 512);
    let gpt = layout.gpt.as_ref().ok_or("GPT expected")?;
    let (primary, backup) = (
        gpt.primary.as_ref().ok_or("primary")?,
        gpt.backup.as_ref().ok_or("backup")?,
    );
    assert!(primary.header_crc_ok && primary.entries_crc_ok);
    assert!(backup.header_crc_ok && backup.entries_crc_ok);
    assert_eq!(primary.disk_guid, "D1D1D1D1-D1D1-D1D1-D1D1-D1D1D1D1D1D1");
    assert_eq!(gpt.entries.len(), 2);
    assert_eq!(
        gpt.entries[0].type_guid,
        "C12A7328-F81F-11D2-BA4B-00A0C93EC93B"
    );
    assert_eq!(gpt.entries[0].name, "EFI");
    assert_eq!(gpt.entries[1].name, "root");
    let mbr = layout.mbr.as_ref().ok_or("MBR expected")?;
    assert!(mbr.signature_valid && mbr.protective);
    assert!(
        layout.findings.iter().all(|f| f.severity == Severity::Info),
        "{:?}",
        layout.findings
    );
    Ok(())
}

#[test]
fn corrupt_primary_header() -> Result<(), Box<dyn std::error::Error>> {
    let mut img = gpt_image(4096, &[(2048, 4000, LINUX, "x")]);
    img[512 + 40] ^= 0xFF; // first usable LBA changed, checksum left stale
    let layout = inspect_bytes(img)?;
    assert!(
        codes(&layout).contains(&"gpt_primary_header_crc"),
        "{:?}",
        codes(&layout)
    );
    assert!(!codes(&layout).contains(&"gpt_backup_header_crc"));
    Ok(())
}

#[test]
fn corrupt_primary_table() -> Result<(), Box<dyn std::error::Error>> {
    let mut img = gpt_image(4096, &[(2048, 4000, LINUX, "x")]);
    img[2 * 512 + 40] ^= 0x01;
    let layout = inspect_bytes(img)?;
    assert!(codes(&layout).contains(&"gpt_primary_entries_crc"));
    assert!(!codes(&layout).contains(&"gpt_backup_entries_crc"));
    assert_eq!(
        layout.gpt.as_ref().map(|g| g.entries[0].last_lba),
        Some(4000)
    );
    Ok(())
}

#[test]
fn backup_missing_when_the_disk_is_larger() -> Result<(), Box<dyn std::error::Error>> {
    let small = gpt_image(4096, &[(2048, 4000, LINUX, "x")]);
    let mut big = small.clone();
    big.resize(8192 * 512, 0);
    let layout = inspect_bytes(big)?;
    let found = codes(&layout);
    assert_eq!(found, ["gpt_backup_not_at_end"]);
    Ok(())
}

#[test]
fn erased_backup_is_reported() -> Result<(), Box<dyn std::error::Error>> {
    let mut img = gpt_image(4096, &[(2048, 4000, LINUX, "x")]);
    let last = 4095 * 512;
    img[last..last + 512].fill(0);
    let layout = inspect_bytes(img)?;
    assert!(codes(&layout).contains(&"gpt_backup_missing"));
    Ok(())
}

#[test]
fn partitions_overlapping_or_leaving_the_area() -> Result<(), Box<dyn std::error::Error>> {
    let layout = inspect_bytes(gpt_image(
        4096,
        &[
            (2048, 3000, LINUX, "a"),
            (2900, 3500, LINUX, "b"),
            (10, 20, LINUX, "c"),
        ],
    ))?;
    let found = codes(&layout);
    assert!(found.contains(&"gpt_entries_overlap"), "{found:?}");
    assert!(found.contains(&"gpt_entry_out_of_range"), "{found:?}");
    Ok(())
}

#[test]
fn each_partition_is_named_in_one_overlap_at_most() -> Result<(), Box<dyn std::error::Error>> {
    let count = 1024;
    let layout = inspect_bytes(crowded_gpt(count, LINUX, |_| (34, 2000)))?;
    let overlaps = codes(&layout)
        .iter()
        .filter(|code| **code == "gpt_entries_overlap")
        .count();
    assert_eq!(overlaps as u64, count - 1);
    Ok(())
}

#[test]
fn every_overlapping_partition_is_named() -> Result<(), Box<dyn std::error::Error>> {
    let overlaps = |parts: &[(u64, u64, [u8; 16], &str)]| -> Result<Vec<String>, BlockError> {
        Ok(inspect_bytes(gpt_image(4096, parts))?
            .findings
            .into_iter()
            .filter(|f| f.code == "gpt_entries_overlap")
            .map(|f| f.message)
            .collect())
    };
    let nested = [
        (3000, 3100, LINUX, "in the first"),
        (2048, 3500, LINUX, "holds the others"),
        (3600, 3700, LINUX, "alone"),
        (3200, 3300, LINUX, "in the first too"),
    ];
    assert_eq!(
        overlaps(&nested)?,
        ["partitions 1 and 2 overlap", "partitions 2 and 4 overlap"]
    );
    let apart = [
        (2048, 2999, LINUX, "touches the next"),
        (3000, 3100, LINUX, "touches the previous"),
        (3050, 2000, LINUX, "ends before it starts"),
    ];
    assert!(overlaps(&apart)?.is_empty());
    let one_sector_shared = [(2048, 3000, LINUX, "a"), (3000, 3100, LINUX, "b")];
    assert_eq!(
        overlaps(&one_sector_shared)?,
        ["partitions 1 and 2 overlap"]
    );
    Ok(())
}

#[test]
fn unaligned_partition_is_informational() -> Result<(), Box<dyn std::error::Error>> {
    let layout = inspect_bytes(gpt_image(4096, &[(2049, 4000, LINUX, "x")]))?;
    let f = layout
        .findings
        .iter()
        .find(|f| f.code == "gpt_entry_unaligned");
    assert!(f.is_some_and(|f| f.severity == Severity::Info));
    Ok(())
}

#[test]
fn gpt_without_protective_mbr() -> Result<(), Box<dyn std::error::Error>> {
    let mut img = gpt_image(4096, &[(2048, 4000, LINUX, "x")]);
    img[446 + 4] = 0;
    let layout = inspect_bytes(img)?;
    assert!(codes(&layout).contains(&"gpt_protective_mbr_missing"));
    Ok(())
}

#[test]
fn classic_mbr() -> Result<(), Box<dyn std::error::Error>> {
    let mut img = vec![0u8; 4096 * 512];
    img[510] = 0x55;
    img[511] = 0xAA;
    for (i, (start, len, kind)) in [(2048u32, 1000u32, 0x0Cu8), (3048, 500, 0x83)]
        .into_iter()
        .enumerate()
    {
        let at = 446 + i * 16;
        img[at] = if i == 0 { 0x80 } else { 0 };
        img[at + 4] = kind;
        put_u32(&mut img, at + 8, start);
        put_u32(&mut img, at + 12, len);
    }
    let layout = inspect_bytes(img)?;
    assert!(layout.gpt.is_none());
    let mbr = layout.mbr.as_ref().ok_or("MBR expected")?;
    assert_eq!(mbr.entries.len(), 2);
    assert!(mbr.entries[0].bootable && !mbr.entries[1].bootable);
    assert_eq!(
        (mbr.entries[1].kind, mbr.entries[1].start_lba),
        (0x83, 3048)
    );
    assert!(layout.findings.is_empty(), "{:?}", layout.findings);
    Ok(())
}

#[test]
fn mbr_with_an_entry_outside_the_disk_or_overlapping() -> Result<(), Box<dyn std::error::Error>> {
    let mut img = vec![0u8; 4096 * 512];
    img[510] = 0x55;
    img[511] = 0xAA;
    for (i, (start, len)) in [(100u32, 500u32), (300, 200), (4000, 500)]
        .into_iter()
        .enumerate()
    {
        let at = 446 + i * 16;
        img[at + 4] = 0x83;
        put_u32(&mut img, at + 8, start);
        put_u32(&mut img, at + 12, len);
    }
    let layout = inspect_bytes(img)?;
    let found = codes(&layout);
    assert!(
        found.contains(&"mbr_entries_overlap") && found.contains(&"mbr_entry_out_of_range"),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn blank_disk_and_tiny_image() -> Result<(), Box<dyn std::error::Error>> {
    let blank = inspect_bytes(vec![0u8; 4096 * 512])?;
    assert!(blank.mbr.is_none() && blank.gpt.is_none());
    assert_eq!(codes(&blank), ["no_partition_table"]);
    let tiny = inspect(&MemoryDevice::new(512, 512)?)?;
    assert_eq!(codes(&tiny), ["too_small"]);
    Ok(())
}

#[test]
fn logical_4096_byte_sector_detected() -> Result<(), Box<dyn std::error::Error>> {
    let sectors = 64usize;
    let bs = 4096usize;
    let mut img = vec![0u8; sectors * bs];
    let h = &mut img[bs..bs + 512];
    h[..8].copy_from_slice(GPT_SIGNATURE);
    put_u32(h, 12, 92);
    put_u64(h, 24, 1);
    put_u64(h, 32, (sectors - 1) as u64);
    put_u64(h, 72, 2);
    put_u32(h, 80, 128);
    put_u32(h, 84, 128);
    let layout = inspect_bytes(img)?;
    assert_eq!(layout.logical_block_size, 4096);
    let primary = layout.gpt.and_then(|g| g.primary).ok_or("header missing")?;
    assert_eq!((primary.read_at_lba, primary.my_lba), (1, 1));
    Ok(())
}

#[test]
fn absurd_table_neither_reads_out_of_bounds_nor_panics() -> Result<(), Box<dyn std::error::Error>> {
    let mut img = gpt_image(4096, &[(2048, 4000, LINUX, "x")]);
    put_u32(&mut img, 512 + 80, u32::MAX);
    put_u32(&mut img, 512 + 84, u32::MAX);
    let layout = inspect_bytes(img)?;
    assert!(codes(&layout).contains(&"gpt_primary_entries_crc"));
    let mut img = gpt_image(4096, &[(2048, 4000, LINUX, "x")]);
    put_u64(&mut img, 512 + 72, u64::MAX / 2);
    assert!(codes(&inspect_bytes(img)?).contains(&"gpt_primary_entries_crc"));
    Ok(())
}

#[test]
fn huge_partition_start_does_not_panic() -> Result<(), Box<dyn std::error::Error>> {
    let huge = 1u64 << 62;
    let img = gpt_image(4096, &[(huge, huge + 1, LINUX, "x")]);
    assert!(codes(&inspect_bytes(img)?).contains(&"gpt_entry_out_of_range"));
    Ok(())
}
