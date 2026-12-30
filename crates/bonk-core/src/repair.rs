// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::bytes::put_u32;
use std::fmt;
use std::ops::Range;

use schemars::JsonSchema;
use serde::Serialize;

use crate::analysis::{ImageKind, ImageReport};
use crate::block::{BlockDevice, BlockError};
use crate::partition::{
    Gpt, GptHeader, GptHeaderFields, Layout, MBR_PROTECTIVE, crc32, gpt_header_bytes, inspect,
    parse_entries,
};
use crate::read_at::read_range;

const REPAIRABLE: [&str; 8] = [
    "gpt_backup_not_at_end",
    "gpt_backup_missing",
    "gpt_backup_header_crc",
    "gpt_backup_entries_crc",
    "gpt_primary_missing",
    "gpt_primary_header_crc",
    "gpt_primary_entries_crc",
    "gpt_headers_not_pointing_to_each_other",
];

#[must_use]
pub fn ranges_rewritten_by_repair(head: &[u8]) -> Vec<Range<u64>> {
    for block in [512usize, 4096] {
        if head.len() < 2 * block || &head[block..block + 8] != b"EFI PART" {
            continue;
        }
        let block = block as u64;
        let mut ranges = Vec::new();
        if head[510] == 0x55 && head[511] == 0xAA {
            for entry in (0..4u64).map(|i| 446 + i * 16) {
                let at = usize::try_from(entry).unwrap_or(0);
                if head[at + 4] == MBR_PROTECTIVE {
                    ranges.push(entry + 8..entry + 16);
                }
            }
        }
        ranges.push(block + 16..block + 20);
        ranges.push(block + 24..block + 56);
        return ranges;
    }
    Vec::new()
}

#[must_use]
pub fn repairs(image: &ImageReport) -> bool {
    !matches!(image.kind, ImageKind::HybridIso | ImageKind::PlainIso)
}

const PRIMARY_LOST: [&str; 2] = ["gpt_primary_missing", "gpt_primary_header_crc"];

#[must_use]
pub fn needs_repair(layout: &Layout) -> bool {
    layout.gpt.is_some() && layout.findings.iter().any(|f| REPAIRABLE.contains(&f.code))
}

#[must_use]
pub fn needs_repair_after_write(layout: &Layout) -> bool {
    needs_repair(layout)
        && !layout
            .findings
            .iter()
            .any(|f| PRIMARY_LOST.contains(&f.code))
}

#[derive(Debug)]
pub enum RepairError {
    Device(BlockError),
    NotGpt,
    NoValidHeader,
    TooSmall,
    PartitionOverTable,
}

impl fmt::Display for RepairError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Device(err) => write!(f, "{err}"),
            Self::NotGpt => write!(f, "no GPT table on this drive"),
            Self::NoValidHeader => write!(
                f,
                "no valid GPT header (primary and backup are damaged): nothing can serve as a model"
            ),
            Self::TooSmall => write!(f, "drive too small for the GPT table and its partitions"),
            Self::PartitionOverTable => write!(
                f,
                "a partition starts where the primary GPT table must be restored"
            ),
        }
    }
}

impl std::error::Error for RepairError {}

impl From<BlockError> for RepairError {
    fn from(err: BlockError) -> Self {
        Self::Device(err)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RepairReport {
    /// What was rewritten, by stable identifiers.
    pub actions: Vec<&'static str>,
    pub backup_header_lba: u64,
    pub last_usable_lba: u64,
}

struct Placement {
    my_lba: u64,
    alternate_lba: u64,
    entries_lba: u64,
}

struct Common<'a> {
    model: &'a GptHeader,
    guid: [u8; 16],
    last_usable: u64,
    table_crc: u32,
    block: usize,
}

fn header_bytes(common: &Common<'_>, at: &Placement) -> Vec<u8> {
    let model = common.model;
    gpt_header_bytes(
        common.block,
        &GptHeaderFields {
            revision: model.revision,
            my_lba: at.my_lba,
            alternate_lba: at.alternate_lba,
            first_usable: model.first_usable_lba,
            last_usable: common.last_usable,
            guid: common.guid,
            entries_lba: at.entries_lba,
            entry_count: model.entry_count,
            entry_size: model.entry_size,
            table_crc: common.table_crc,
        },
    )
}

fn disk_guid_bytes(
    dev: &dyn BlockDevice,
    header_lba: u64,
    block: u64,
) -> Result<[u8; 16], BlockError> {
    let sector = read_range(dev, header_lba * block, 72)?;
    let mut guid = [0u8; 16];
    guid.copy_from_slice(&sector[56..72]);
    Ok(guid)
}

struct Rebuild {
    model: GptHeader,
    from_primary: bool,
    guid: [u8; 16],
    table: Vec<u8>,
    table_crc: u32,
    last: u64,
    last_usable: u64,
    backup_table_lba: u64,
    primary_entries_lba: u64,
}

fn plan(dev: &dyn BlockDevice, gpt: &Gpt, block: u64) -> Result<Rebuild, RepairError> {
    let last = (dev.size() / block).saturating_sub(1);
    let good = |h: &Option<GptHeader>| h.clone().filter(|h| h.header_crc_ok && h.entries_crc_ok);
    let (model, from_primary) = match (good(&gpt.primary), good(&gpt.backup)) {
        (Some(h), _) => (h, true),
        (None, Some(h)) => (h, false),
        (None, None) => return Err(RepairError::NoValidHeader),
    };
    let guid = disk_guid_bytes(dev, model.read_at_lba, block)?;
    let table_len = u64::from(model.entry_count) * u64::from(model.entry_size);
    let mut table = read_range(dev, model.entries_lba * block, table_len)?;
    let table_crc = crc32(&table);
    let entries = parse_entries(&table, model.entry_size);
    let table_sectors = table_len.div_ceil(block);
    let backup_table_lba = last
        .checked_sub(table_sectors)
        .ok_or(RepairError::TooSmall)?;
    let last_usable = backup_table_lba
        .checked_sub(1)
        .ok_or(RepairError::TooSmall)?;
    let primary_entries_lba = if from_primary { model.entries_lba } else { 2 };
    let first_usable = model
        .first_usable_lba
        .max(primary_entries_lba + table_sectors);
    if last_usable < first_usable || entries.iter().any(|e| e.last_lba > last_usable) {
        return Err(RepairError::TooSmall);
    }
    let table_end = primary_entries_lba + table_sectors;
    if !from_primary && entries.iter().any(|e| e.first_lba < table_end) {
        return Err(RepairError::PartitionOverTable);
    }
    let padded = usize::try_from(table_sectors * block).unwrap_or(table.len());
    table.resize(padded, 0);
    Ok(Rebuild {
        model: GptHeader {
            first_usable_lba: first_usable,
            ..model
        },
        from_primary,
        guid,
        table,
        table_crc,
        last,
        last_usable,
        backup_table_lba,
        primary_entries_lba,
    })
}

pub fn repair_gpt(dev: &mut dyn BlockDevice) -> Result<RepairReport, RepairError> {
    let layout = inspect(dev)?;
    let gpt = layout.gpt.as_ref().ok_or(RepairError::NotGpt)?;
    let block = u64::from(layout.logical_block_size);
    let r = plan(dev, gpt, block)?;
    let mut actions = write_copies(dev, &r, block)?;
    if resize_protective_mbr(dev, r.last, block)? {
        actions.push("protective_mbr_resized");
    }
    dev.flush()?;
    Ok(RepairReport {
        actions,
        backup_header_lba: r.last,
        last_usable_lba: r.last_usable,
    })
}

fn write_copies(
    dev: &mut dyn BlockDevice,
    r: &Rebuild,
    block: u64,
) -> Result<Vec<&'static str>, RepairError> {
    let mut actions = Vec::new();
    let common = Common {
        model: &r.model,
        guid: r.guid,
        last_usable: r.last_usable,
        table_crc: r.table_crc,
        block: usize::try_from(block).unwrap_or(512),
    };
    dev.write_at(r.backup_table_lba * block, &r.table)?;
    actions.push("backup_table_written");
    let backup = Placement {
        my_lba: r.last,
        alternate_lba: 1,
        entries_lba: r.backup_table_lba,
    };
    dev.write_at(r.last * block, &header_bytes(&common, &backup))?;
    actions.push("backup_header_written");
    if !r.from_primary {
        dev.write_at(2 * block, &r.table)?;
        actions.push("primary_table_restored");
    }
    let primary = Placement {
        my_lba: 1,
        alternate_lba: r.last,
        entries_lba: r.primary_entries_lba,
    };
    dev.write_at(block, &header_bytes(&common, &primary))?;
    actions.push(if r.from_primary {
        "primary_header_updated"
    } else {
        "primary_header_restored"
    });
    Ok(actions)
}

fn resize_protective_mbr(
    dev: &mut dyn BlockDevice,
    last: u64,
    block: u64,
) -> Result<bool, RepairError> {
    let mut sector0 = read_range(dev, 0, block)?;
    let protective = (0..4)
        .map(|i| 446 + i * 16)
        .find(|at| sector0[at + 4] == MBR_PROTECTIVE);
    let Some(at) = protective.filter(|_| sector0[510] == 0x55 && sector0[511] == 0xAA) else {
        return Ok(false);
    };
    let sectors = u32::try_from(last).unwrap_or(u32::MAX);
    let current = u32::from_le_bytes([
        sector0[at + 12],
        sector0[at + 13],
        sector0[at + 14],
        sector0[at + 15],
    ]);
    if current == sectors {
        return Ok(false);
    }
    put_u32(&mut sector0, at + 8, 1);
    put_u32(&mut sector0, at + 12, sectors);
    dev.write_at(0, &sector0)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::MemoryDevice;
    use crate::bytes::put_u64;
    use crate::partition::testing::{ESP, LINUX, gpt_image, reseal};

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
    fn written_image_without_a_primary_gpt_is_not_repaired()
    -> Result<(), Box<dyn std::error::Error>> {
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
    fn partitions_of_the_restored_table_are_the_ones_guarded()
    -> Result<(), Box<dyn std::error::Error>> {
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
    fn nothing_valid_or_no_gpt_is_an_error_without_writing()
    -> Result<(), Box<dyn std::error::Error>> {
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
    fn announced_ranges_cover_exactly_what_the_repair_changes()
    -> Result<(), Box<dyn std::error::Error>> {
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
}
