// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::ops::Range;

use super::{Rebuild, RepairError};
use crate::block::{BlockDevice, BlockError};
use crate::bytes::u32_le;
use crate::fat::Fat;
use crate::iso9660::{self, FIRST_DESCRIPTOR, PRIMARY_DESCRIPTOR};
use crate::partition::{GPT_SIGNATURE, Layout, MBR_PROTECTIVE, Mbr};
use crate::read_at::{OnDevice, read_range};

const TYPE_GUID: Range<usize> = 0..16;
const UNIQUE_GUID: Range<usize> = 16..32;
const DISK_GUID: Range<usize> = 56..72;
const ISO: &str = "an ISO 9660 volume";
const UNKNOWN: &str = "data at its start";

struct Mark {
    offset: u64,
    bytes: &'static [u8],
    what: &'static str,
}

const fn mark(offset: u64, bytes: &'static [u8], what: &'static str) -> Mark {
    Mark {
        offset,
        bytes,
        what,
    }
}

const MARKS: [Mark; 12] = [
    mark(3, b"EXFAT   ", "an exFAT volume"),
    mark(3, b"NTFS    ", "an NTFS volume"),
    mark(3, b"-FVE-FS-", "a BitLocker volume"),
    mark(0, b"LUKS\xBA\xBE", "a LUKS volume"),
    mark(0, b"XFSB", "an XFS volume"),
    mark(512, b"LABELONE", "an LVM volume"),
    mark(1080, &[0x53, 0xEF], "an ext volume"),
    mark(4086, b"SWAPSPACE2", "a swap area"),
    mark(4096, &[0xFC, 0x4E, 0x2B, 0xA9], "a RAID member"),
    mark(0x8001, b"CD001", ISO),
    mark(0x8001, b"BEA01", "a UDF volume"),
    mark(0x1_0040, b"_BHRfS_M", "a Btrfs volume"),
];

pub(super) fn refuse_occupied(
    dev: &dyn BlockDevice,
    layout: &Layout,
    rebuild: &Rebuild,
) -> Result<(), RepairError> {
    let block = u64::from(layout.logical_block_size);
    let table_end = 2 + rebuild.table.len() as u64 / block;
    let start = 1..if rebuild.from_primary { 2 } else { table_end };
    let end = rebuild.backup_table_lba..rebuild.last + 1;
    if let Some(mbr) = &layout.mbr
        && [&start, &end].iter().any(|zone| partition_over(mbr, zone))
    {
        return Err(RepairError::MbrPartitionOverTable);
    }
    let protected = layout
        .mbr
        .as_ref()
        .is_some_and(|mbr| mbr.signature_valid && mbr.protective);
    let found = match iso_over(dev, end.start * block)? {
        Some(iso) => Some(iso),
        None if rebuild.from_primary && protected => None,
        None if rebuild.from_primary => volume_in(dev, 0..block)?,
        None => use_since_the_backup(dev, rebuild, protected, block)?,
    };
    found.map_or(Ok(()), |what| Err(RepairError::Occupied(what)))
}

fn partition_over(mbr: &Mbr, zone: &Range<u64>) -> bool {
    mbr.entries
        .iter()
        .filter(|entry| entry.kind != MBR_PROTECTIVE && entry.sectors > 0)
        .any(|entry| {
            let first = u64::from(entry.start_lba);
            first < zone.end && zone.start < first + u64::from(entry.sectors)
        })
}

fn iso_over(dev: &dyn BlockDevice, end: u64) -> Result<Option<&'static str>, BlockError> {
    let at = FIRST_DESCRIPTOR * iso9660::SECTOR;
    if dev.size() < at + iso9660::SECTOR {
        return Ok(None);
    }
    let descriptor = read_range(dev, at, iso9660::SECTOR)?;
    let bytes = u64::from(u32_le(&descriptor, 80)) * iso9660::SECTOR;
    let over = iso9660::is_descriptor(&descriptor, PRIMARY_DESCRIPTOR) && bytes > end;
    Ok(over.then_some(ISO))
}

fn volume_in(dev: &dyn BlockDevice, bytes: Range<u64>) -> Result<Option<&'static str>, BlockError> {
    for mark in MARKS.iter().filter(|mark| bytes.contains(&mark.offset)) {
        let len = mark.bytes.len() as u64;
        if mark.offset + len <= dev.size() && read_range(dev, mark.offset, len)? == mark.bytes {
            return Ok(Some(mark.what));
        }
    }
    let fat = bytes.start == 0 && Fat::open(&OnDevice(dev), 0).is_some();
    Ok(fat.then_some("a FAT volume"))
}

fn use_since_the_backup(
    dev: &dyn BlockDevice,
    rebuild: &Rebuild,
    protected: bool,
    block: u64,
) -> Result<Option<&'static str>, BlockError> {
    let table_end = 2 * block + rebuild.table.len() as u64;
    let seen = if protected {
        block..table_end
    } else {
        0..u64::MAX
    };
    if let Some(volume) = volume_in(dev, seen)? {
        return Ok(Some(volume));
    }
    let free = protected || blank(&read_range(dev, 0, block)?);
    let known = free
        && header_of(&read_range(dev, block, block)?, rebuild)
        && table_of(
            &read_range(dev, 2 * block, rebuild.table.len() as u64)?,
            rebuild,
        );
    Ok((!known).then_some(UNKNOWN))
}

fn blank(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| *byte == 0)
}

fn header_of(sector: &[u8], rebuild: &Rebuild) -> bool {
    blank(sector) || sector.starts_with(GPT_SIGNATURE) || sector[DISK_GUID] == rebuild.guid
}

fn table_of(table: &[u8], rebuild: &Rebuild) -> bool {
    let size = rebuild.model.entry_size as usize;
    table
        .chunks(size)
        .zip(rebuild.table.chunks(size))
        .all(|(now, saved)| {
            blank(now)
                || !blank(saved)
                    && [TYPE_GUID, UNIQUE_GUID].into_iter().any(|guid| {
                        now[guid.clone()] == saved[guid.clone()] && !blank(&saved[guid])
                    })
        })
}
