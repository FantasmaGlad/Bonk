// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;
use crate::block::MemoryDevice;
use crate::bytes::put_u64;
use crate::partition::testing::{ESP, LINUX, gpt_image, reseal};

mod cut;
mod limits;
mod occupied;

fn image() -> Vec<u8> {
    gpt_image(
        4096,
        &[(2048, 2559, ESP, "EFI"), (2560, 4000, LINUX, "root")],
    )
}

fn image_table_at(lba: u64) -> Vec<u8> {
    let mut img = image();
    let count = u32::from_le_bytes([img[592], img[593], img[594], img[595]]) as usize;
    let size = u32::from_le_bytes([img[596], img[597], img[598], img[599]]) as usize;
    let table = img[1024..1024 + count * size].to_vec();
    img[1024..1024 + count * size].fill(0);
    let at = usize::try_from(lba * 512).unwrap_or(0);
    img[at..at + table.len()].copy_from_slice(&table);
    put_u64(&mut img, 512 + 72, lba);
    put_u32(&mut img, 512 + 16, 0);
    let crc = crc32(&img[512..512 + 92]);
    put_u32(&mut img, 512 + 16, crc);
    img
}

fn codes(layout: &Layout) -> Vec<&'static str> {
    layout.findings.iter().map(|f| f.code).collect()
}

fn grown(bytes: &[u8], total_sectors: usize) -> Result<MemoryDevice, BlockError> {
    let mut big = bytes.to_vec();
    big.resize(total_sectors * 512, 0);
    MemoryDevice::from_bytes(big, 512)
}

#[test]
fn iso_keeps_its_tables_and_a_disk_image_is_repaired() {
    use crate::analysis::{ImageKind, ImageReport};
    let report = |kind| ImageReport {
        kind,
        bios: true,
        uefi: true,
        udf: false,
        el_torito: false,
        declared_bytes: None,
        truncated: None,
    };
    for (kind, expected) in [
        (ImageKind::HybridIso, false),
        (ImageKind::PlainIso, false),
        (ImageKind::BootableDisk, true),
        (ImageKind::DataDisk, true),
        (ImageKind::Unknown, true),
    ] {
        assert_eq!(repairs(&report(kind)), expected, "{kind:?}");
    }
}

#[test]
fn disk_larger_than_the_image_the_backup_returns_to_the_end()
-> Result<(), Box<dyn std::error::Error>> {
    let mut dev = grown(&image(), 8192)?;
    let before = inspect(&dev)?;
    assert!(needs_repair(&before), "{:?}", codes(&before));
    let report = repair_gpt(&mut dev)?;
    assert_eq!(report.backup_header_lba, 8191);
    assert_eq!(report.last_usable_lba, 8191 - 32 - 1);
    assert!(report.actions.contains(&"protective_mbr_resized"));
    let after = inspect(&dev)?;
    assert!(!needs_repair(&after), "{:?}", codes(&after));
    let gpt = after.gpt.as_ref().ok_or("GPT")?;
    let (p, b) = (
        gpt.primary.as_ref().ok_or("primary")?,
        gpt.backup.as_ref().ok_or("backup")?,
    );
    assert!(p.header_crc_ok && p.entries_crc_ok && b.header_crc_ok && b.entries_crc_ok);
    assert_eq!(
        (p.alternate_lba, b.my_lba, b.alternate_lba),
        (8191, 8191, 1)
    );
    assert_eq!(p.disk_guid, "D1D1D1D1-D1D1-D1D1-D1D1-D1D1D1D1D1D1");
    assert_eq!(gpt.entries.len(), 2);
    assert_eq!(
        (gpt.entries[1].first_lba, gpt.entries[1].last_lba),
        (2560, 4000)
    );
    assert_eq!(gpt.entries[1].name, "root");
    let mbr = after.mbr.as_ref().ok_or("MBR")?;
    assert_eq!(mbr.entries[0].sectors, 8191);
    Ok(())
}

#[test]
fn written_image_without_a_primary_gpt_is_not_repaired() -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = image();
    bytes[512..1024].fill(0);
    let dev = MemoryDevice::from_bytes(bytes, 512)?;
    let layout = inspect(&dev)?;
    assert!(needs_repair(&layout), "{:?}", codes(&layout));
    assert!(!needs_repair_after_write(&layout));
    let grown = inspect(&grown(&image(), 8192)?)?;
    assert!(needs_repair_after_write(&grown), "{:?}", codes(&grown));
    Ok(())
}

#[test]
fn repair_is_idempotent() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = grown(&image(), 8192)?;
    repair_gpt(&mut dev)?;
    let once = dev.as_bytes().to_vec();
    let report = repair_gpt(&mut dev)?;
    assert!(!report.actions.contains(&"protective_mbr_resized"));
    assert_eq!(dev.as_bytes(), once.as_slice());
    Ok(())
}

#[test]
fn damaged_primary_restored_from_the_backup() -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = image();
    bytes[512..1024].fill(0);
    bytes[1024..1024 + 128].fill(0);
    let mut dev = MemoryDevice::from_bytes(bytes, 512)?;
    let before = inspect(&dev)?;
    assert!(codes(&before).contains(&"gpt_primary_missing"));
    let report = repair_gpt(&mut dev)?;
    assert!(
        report.actions.contains(&"primary_header_restored")
            && report.actions.contains(&"primary_table_restored")
    );
    let after = inspect(&dev)?;
    assert!(!needs_repair(&after), "{:?}", codes(&after));
    assert_eq!(after.gpt.as_ref().map(|g| g.entries.len()), Some(2));
    Ok(())
}

#[test]
fn backup_found_at_the_end_when_a_damaged_primary_names_another_sector()
-> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = image();
    put_u64(&mut bytes, 512 + 32, 1000);
    let mut dev = MemoryDevice::from_bytes(bytes, 512)?;
    let report = repair_gpt(&mut dev)?;
    assert!(report.actions.contains(&"primary_header_restored"));
    assert!(!needs_repair(&inspect(&dev)?));
    Ok(())
}

#[test]
fn table_is_not_restored_over_a_partition() -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = gpt_image(4096, &[(3, 2559, ESP, "EFI"), (2560, 4000, LINUX, "root")]);
    bytes[512..1024].fill(0);
    let before = bytes.clone();
    let mut dev = MemoryDevice::from_bytes(bytes, 512)?;
    assert!(matches!(
        repair_gpt(&mut dev),
        Err(RepairError::PartitionOverTable)
    ));
    let mut after = vec![0u8; before.len()];
    dev.read_at(0, &mut after)?;
    assert_eq!(after, before);
    Ok(())
}

fn with_differing_backup(first_lba: u64, last_lba: u64) -> Vec<u8> {
    let mut bytes = image();
    let table = (4096 - 33) * 512;
    put_u64(&mut bytes, table + 128 + 32, first_lba);
    put_u64(&mut bytes, table + 128 + 40, last_lba);
    reseal(&mut bytes, 4095);
    bytes[512 + 40] ^= 0xFF;
    bytes
}

#[test]
fn partitions_of_the_restored_table_are_the_ones_guarded() -> Result<(), Box<dyn std::error::Error>>
{
    for (range, refusal) in [
        ((10, 2000), "a partition starts where"),
        ((2560, 4090), "drive too small"),
    ] {
        let before = with_differing_backup(range.0, range.1);
        let mut dev = MemoryDevice::from_bytes(before.clone(), 512)?;
        let gpt = inspect(&dev)?.gpt.ok_or("GPT")?;
        assert_eq!(gpt.entries[1].first_lba, 2560, "read from the primary");
        let refused = repair_gpt(&mut dev).map_err(|error| error.to_string());
        assert!(
            matches!(&refused, Err(why) if why.contains(refusal)),
            "{refused:?}"
        );
        assert_eq!(dev.as_bytes(), before.as_slice());
    }
    Ok(())
}

#[test]
fn damaged_backup_rebuilt_from_the_primary() -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = image();
    let last = 4095 * 512;
    bytes[last + 40] ^= 0xFF;
    let mut dev = MemoryDevice::from_bytes(bytes, 512)?;
    assert!(needs_repair(&inspect(&dev)?));
    repair_gpt(&mut dev)?;
    assert!(!needs_repair(&inspect(&dev)?));
    Ok(())
}

#[test]
fn nothing_valid_or_no_gpt_is_an_error_without_writing() -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = image();
    bytes[512 + 40] ^= 0xFF;
    let last = 4095 * 512;
    bytes[last + 40] ^= 0xFF;
    let mut dev = MemoryDevice::from_bytes(bytes.clone(), 512)?;
    assert!(matches!(
        repair_gpt(&mut dev),
        Err(RepairError::NoValidHeader)
    ));
    assert_eq!(dev.as_bytes(), bytes.as_slice());

    let mut blank = MemoryDevice::new(4096 * 512, 512)?;
    assert!(matches!(repair_gpt(&mut blank), Err(RepairError::NotGpt)));
    Ok(())
}

#[test]
fn disk_too_small_for_the_partitions_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = image();
    let small = MemoryDevice::from_bytes(bytes[..3000 * 512].to_vec(), 512)?;
    let mut small = small;
    assert!(matches!(repair_gpt(&mut small), Err(RepairError::TooSmall)));
    Ok(())
}

#[test]
fn announced_ranges_cover_exactly_what_the_repair_changes() -> Result<(), Box<dyn std::error::Error>>
{
    for image in [image(), image_table_at(40)] {
        check_ranges_cover_repair(&image)?;
    }
    Ok(())
}

fn check_ranges_cover_repair(image: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let ranges = ranges_rewritten_by_repair(image);
    assert!(!ranges.is_empty());
    let mut dev = grown(image, 4096 * 4)?;
    let report = repair_gpt(&mut dev)?;
    assert!(!report.actions.is_empty());
    let after = dev.as_bytes();
    let changed: Vec<u64> = (0..image.len())
        .filter(|&i| after[i] != image[i])
        .map(|i| i as u64)
        .collect();
    assert!(
        !changed.is_empty(),
        "the repair should have changed the image"
    );
    for offset in changed {
        assert!(
            ranges.iter().any(|r| r.contains(&offset)),
            "byte {offset} changed but not reported ({ranges:?})"
        );
    }
    Ok(())
}

#[test]
fn repair_leaves_the_primary_table_where_the_image_puts_it()
-> Result<(), Box<dyn std::error::Error>> {
    let source = image_table_at(40);
    let mut dev = grown(&source, 4096 * 4)?;
    let report = repair_gpt(&mut dev)?;
    assert!(report.actions.contains(&"primary_header_updated"));
    let layout = inspect(&dev)?;
    let gpt = layout.gpt.as_ref().ok_or("gpt")?;
    let primary = gpt.primary.as_ref().ok_or("primary header")?;
    assert_eq!(primary.entries_lba, 40, "the table did not move");
    assert!(
        primary.header_crc_ok && primary.entries_crc_ok,
        "{primary:?}"
    );
    assert!(!needs_repair(&layout), "{:?}", codes(&layout));
    assert_eq!(
        dev.as_bytes()[40 * 512..72 * 512],
        source[40 * 512..72 * 512]
    );
    Ok(())
}

#[test]
fn image_without_gpt_announces_no_range() {
    assert!(ranges_rewritten_by_repair(&[0u8; 8192]).is_empty());
    assert!(ranges_rewritten_by_repair(&[0u8; 100]).is_empty());
}
