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

mod occupied;
#[cfg(test)]
mod tests;

use occupied::refuse_occupied;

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

const WAY_OUT: &str = "the repair wrote nothing. Copy the files of this drive elsewhere, then format it or write the image again";

#[derive(Debug)]
pub enum RepairError {
    Device(BlockError),
    NotGpt,
    NoValidHeader,
    TooSmall,
    PartitionOverTable,
    MbrPartitionOverTable,
    Occupied(&'static str),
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
            Self::MbrPartitionOverTable => write!(
                f,
                "an MBR partition covers sectors that the GPT would overwrite: {WAY_OUT}"
            ),
            Self::Occupied(what) => write!(
                f,
                "the drive holds {what} that the GPT would overwrite: {WAY_OUT}"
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

fn plan(dev: &dyn BlockDevice, layout: &Layout) -> Result<Rebuild, RepairError> {
    let gpt = layout.gpt.as_ref().ok_or(RepairError::NotGpt)?;
    let rebuild = rebuild(dev, gpt, u64::from(layout.logical_block_size))?;
    refuse_occupied(dev, layout, &rebuild)?;
    Ok(rebuild)
}

fn rebuild(dev: &dyn BlockDevice, gpt: &Gpt, block: u64) -> Result<Rebuild, RepairError> {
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
    let block = u64::from(layout.logical_block_size);
    let r = plan(dev, &layout)?;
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
    let common = Common {
        model: &r.model,
        guid: r.guid,
        last_usable: r.last_usable,
        table_crc: r.table_crc,
        block: usize::try_from(block).unwrap_or(512),
    };
    let primary = header_bytes(
        &common,
        &Placement {
            my_lba: 1,
            alternate_lba: r.last,
            entries_lba: r.primary_entries_lba,
        },
    );
    let backup = header_bytes(
        &common,
        &Placement {
            my_lba: r.last,
            alternate_lba: 1,
            entries_lba: r.backup_table_lba,
        },
    );
    if r.from_primary {
        dev.write_at(r.backup_table_lba * block, &r.table)?;
        dev.write_at(r.last * block, &backup)?;
        dev.write_at(block, &primary)?;
        return Ok(vec![
            "backup_table_written",
            "backup_header_written",
            "primary_header_updated",
        ]);
    }
    dev.write_at(r.primary_entries_lba * block, &r.table)?;
    dev.write_at(block, &primary)?;
    dev.flush()?;
    dev.write_at(r.backup_table_lba * block, &r.table)?;
    dev.write_at(r.last * block, &backup)?;
    Ok(vec![
        "primary_table_restored",
        "primary_header_restored",
        "backup_table_written",
        "backup_header_written",
    ])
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
