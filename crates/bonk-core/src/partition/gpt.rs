// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::block::{BlockDevice, BlockError};

use super::{
    ALIGNMENT_BYTES, GPT_ENTRIES_LIMIT, GPT_HEADER_MIN, GPT_SIGNATURE, Gpt, GptEntry, GptHeader,
    Severity, crc32, guid, u32_le, u64_le,
};
use crate::read_at::read_range;

pub(super) type HeaderAndEntries = (GptHeader, Vec<GptEntry>);

pub(super) fn read_header(
    dev: &dyn BlockDevice,
    lba: u64,
    block: u64,
) -> Result<Option<HeaderAndEntries>, BlockError> {
    let Some(offset) = sector_offset(dev, lba, block) else {
        return Ok(None);
    };
    let sector = read_range(dev, offset, block)?;
    if sector.len() < GPT_HEADER_MIN || &sector[..8] != GPT_SIGNATURE {
        return Ok(None);
    }
    let header_size = u32_le(&sector, 12);
    let header_crc_ok = header_crc_ok(&sector, header_size);
    let entries_lba = u64_le(&sector, 72);
    let entry_count = u32_le(&sector, 80);
    let entry_size = u32_le(&sector, 84);
    let entries_crc = u32_le(&sector, 88);

    let (entries, entries_crc_ok) = read_entries(
        dev,
        block,
        entries_lba,
        entry_count,
        entry_size,
        entries_crc,
    )?;

    Ok(Some((
        GptHeader {
            read_at_lba: lba,
            revision: u32_le(&sector, 8),
            header_size,
            header_crc_ok,
            my_lba: u64_le(&sector, 24),
            alternate_lba: u64_le(&sector, 32),
            first_usable_lba: u64_le(&sector, 40),
            last_usable_lba: u64_le(&sector, 48),
            disk_guid: guid(&sector[56..72]),
            entries_lba,
            entry_count,
            entry_size,
            entries_crc_ok,
        },
        entries,
    )))
}

fn sector_offset(dev: &dyn BlockDevice, lba: u64, block: u64) -> Option<u64> {
    lba.checked_mul(block).filter(|offset| {
        offset
            .checked_add(block)
            .is_some_and(|end| end <= dev.size())
    })
}

fn header_crc_ok(sector: &[u8], header_size: u32) -> bool {
    let header_len = usize::try_from(header_size).unwrap_or(usize::MAX);
    (GPT_HEADER_MIN..=sector.len()).contains(&header_len) && {
        let mut copy = sector[..header_len].to_vec();
        copy[16..20].fill(0);
        crc32(&copy) == u32_le(sector, 16)
    }
}

fn read_entries(
    dev: &dyn BlockDevice,
    block: u64,
    entries_lba: u64,
    entry_count: u32,
    entry_size: u32,
    entries_crc: u32,
) -> Result<(Vec<GptEntry>, bool), BlockError> {
    let table_bytes = u64::from(entry_count) * u64::from(entry_size);
    let plausible = entry_size >= 128
        && entry_size.is_multiple_of(8)
        && table_bytes > 0
        && table_bytes <= GPT_ENTRIES_LIMIT
        && entries_lba.checked_mul(block).is_some_and(|start| {
            start
                .checked_add(table_bytes.div_ceil(block) * block)
                .is_some_and(|end| end <= dev.size())
        });
    if !plausible {
        return Ok((Vec::new(), false));
    }
    let raw = read_range(dev, entries_lba * block, table_bytes)?;
    Ok((parse_entries(&raw, entry_size), crc32(&raw) == entries_crc))
}

pub(crate) fn parse_entries(raw: &[u8], entry_size: u32) -> Vec<GptEntry> {
    let size = usize::try_from(entry_size).unwrap_or(usize::MAX);
    raw.chunks_exact(size)
        .enumerate()
        .filter(|(_, entry)| entry[..16].iter().any(|b| *b != 0))
        .map(|(index, entry)| {
            let units: Vec<u16> = entry[56..size.min(128)]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .take_while(|unit| *unit != 0)
                .collect();
            GptEntry {
                index: u32::try_from(index).unwrap_or(u32::MAX),
                type_guid: guid(&entry[0..16]),
                unique_guid: guid(&entry[16..32]),
                first_lba: u64_le(entry, 32),
                last_lba: u64_le(entry, 40),
                attributes: u64_le(entry, 48),
                name: String::from_utf16_lossy(&units),
            }
        })
        .collect()
}

pub(super) fn check_gpt(
    gpt: &Gpt,
    block: u64,
    last_lba: u64,
    note: &mut impl FnMut(Severity, &'static str, String),
) {
    check_gpt_headers(gpt, last_lba, note);
    check_gpt_entries(gpt, block, note);
}

type Note<'a> = dyn FnMut(Severity, &'static str, String) + 'a;

pub(super) fn check_gpt_headers(
    gpt: &Gpt,
    last_lba: u64,
    note: &mut impl FnMut(Severity, &'static str, String),
) {
    match &gpt.primary {
        None => note(
            Severity::Error,
            "gpt_primary_missing",
            "primary GPT header (sector 1) missing or unreadable".to_owned(),
        ),
        Some(h) => check_primary(h, note),
    }
    match &gpt.backup {
        None => note(
            Severity::Warning,
            "gpt_backup_missing",
            "backup GPT header missing: truncated image, or a disk larger than the written \
             image (the backup is not at the end)"
                .to_owned(),
        ),
        Some(b) => {
            check_backup(b, last_lba, note);
            if let Some(p) = &gpt.primary {
                check_pair(p, b, note);
            }
        }
    }
}

fn check_primary(h: &GptHeader, note: &mut Note<'_>) {
    if !h.header_crc_ok {
        note(
            Severity::Error,
            "gpt_primary_header_crc",
            "wrong primary GPT header checksum".to_owned(),
        );
    }
    if !h.entries_crc_ok {
        note(
            Severity::Error,
            "gpt_primary_entries_crc",
            "wrong primary partition table checksum or unreadable table".to_owned(),
        );
    }
    if h.my_lba != 1 {
        note(
            Severity::Error,
            "gpt_primary_wrong_location",
            format!("the primary header claims sector {} instead of 1", h.my_lba),
        );
    }
}

fn check_backup(b: &GptHeader, last_lba: u64, note: &mut Note<'_>) {
    if !b.header_crc_ok {
        note(
            Severity::Error,
            "gpt_backup_header_crc",
            "wrong backup GPT header checksum".to_owned(),
        );
    }
    if !b.entries_crc_ok {
        note(
            Severity::Error,
            "gpt_backup_entries_crc",
            "wrong backup table checksum or unreadable table".to_owned(),
        );
    }
    if b.read_at_lba != last_lba {
        note(
            Severity::Warning,
            "gpt_backup_not_at_end",
            format!(
                "the backup GPT is at sector {}, not the last one ({last_lba}): \
                 disk larger than the written image",
                b.read_at_lba
            ),
        );
    }
}

fn check_pair(p: &GptHeader, b: &GptHeader, note: &mut Note<'_>) {
    if p.disk_guid != b.disk_guid {
        note(
            Severity::Error,
            "gpt_guid_mismatch",
            "the disk GUID differs between the primary and backup GPT".to_owned(),
        );
    }
    if p.alternate_lba != b.read_at_lba || b.alternate_lba != 1 {
        note(
            Severity::Warning,
            "gpt_headers_not_pointing_to_each_other",
            format!(
                "the primary names sector {} for the backup (read at {}), the backup \
                 names sector {} for the primary",
                p.alternate_lba, b.read_at_lba, b.alternate_lba
            ),
        );
    }
}

pub(super) fn check_gpt_entries(
    gpt: &Gpt,
    block: u64,
    note: &mut impl FnMut(Severity, &'static str, String),
) {
    let usable = gpt
        .primary
        .as_ref()
        .or(gpt.backup.as_ref())
        .map(|h| (h.first_usable_lba, h.last_usable_lba));
    for entry in &gpt.entries {
        check_entry(entry, usable, block, note);
    }
    check_overlaps(&gpt.entries, note);
}

fn check_overlaps(entries: &[GptEntry], note: &mut Note<'_>) {
    let mut by_start: Vec<&GptEntry> = entries
        .iter()
        .filter(|entry| entry.first_lba <= entry.last_lba)
        .collect();
    by_start.sort_by_key(|entry| entry.first_lba);
    let mut furthest: Option<&GptEntry> = None;
    for entry in by_start {
        if let Some(before) = furthest
            && entry.first_lba <= before.last_lba
        {
            let (a, b) = (
                before.index.min(entry.index) + 1,
                before.index.max(entry.index) + 1,
            );
            note(
                Severity::Error,
                "gpt_entries_overlap",
                format!("partitions {a} and {b} overlap"),
            );
        }
        if furthest.is_none_or(|before| entry.last_lba > before.last_lba) {
            furthest = Some(entry);
        }
    }
}

fn check_entry(entry: &GptEntry, usable: Option<(u64, u64)>, block: u64, note: &mut Note<'_>) {
    if entry.last_lba < entry.first_lba {
        note(
            Severity::Error,
            "gpt_entry_bad_range",
            format!(
                "partition {}: end ({}) before start ({})",
                entry.index + 1,
                entry.last_lba,
                entry.first_lba
            ),
        );
        return;
    }
    if let Some((first, last)) = usable
        && (entry.first_lba < first || entry.last_lba > last)
    {
        note(
            Severity::Error,
            "gpt_entry_out_of_range",
            format!(
                "partition {}: sectors {} to {} outside the usable area ({first} to {last})",
                entry.index + 1,
                entry.first_lba,
                entry.last_lba
            ),
        );
    }
    let start = entry.first_lba.checked_mul(block);
    if start.is_some_and(|start| !start.is_multiple_of(ALIGNMENT_BYTES)) {
        note(
            Severity::Info,
            "gpt_entry_unaligned",
            format!(
                "partition {}: starts at sector {}, not aligned on 1 MiB",
                entry.index + 1,
                entry.first_lba
            ),
        );
    }
}
