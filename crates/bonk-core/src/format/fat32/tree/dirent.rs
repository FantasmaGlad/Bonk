// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::collections::{BTreeMap, BTreeSet};

use crate::fat::{LONG_NAME_SLOTS, short_checksum};
use crate::format::FormatError;
use crate::format::fat32::tree::{
    ATTR_ARCHIVE, ATTR_DIRECTORY, ATTR_LABEL, ATTR_LONG_NAME, ENTRY, FIXED_DATE, LONG_NAME_UNITS,
    MAX_DIRECTORY_ENTRIES, MAX_NAME_UNITS, Row,
};
use crate::format::fat32::{self, ROOT_CLUSTER, narrow};
use crate::format::tree::{ChildKind, Children, NewFile, Placed};

pub(super) fn is_plain_short(name: &str) -> bool {
    let (base, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let good = |part: &str, max: usize| {
        part.len() <= max
            && part
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    };
    !base.is_empty() && good(base, 8) && good(ext, 3)
}

pub(super) fn short_chars(part: &str, max: usize) -> String {
    part.chars()
        .filter_map(|c| {
            let c = c.to_ascii_uppercase();
            (c.is_ascii_alphanumeric() || c == '_' || c == '-').then_some(c)
        })
        .take(max)
        .collect()
}

pub(super) fn pack_short(base: &str, ext: &str) -> [u8; 11] {
    let mut field = [b' '; 11];
    for (slot, byte) in field[..8].iter_mut().zip(base.bytes()) {
        *slot = byte;
    }
    for (slot, byte) in field[8..].iter_mut().zip(ext.bytes()) {
        *slot = byte;
    }
    field
}

const SUFFIX_DIGITS: u32 = 6;

#[derive(Default)]
pub(super) struct ShortNames {
    plain: BTreeSet<[u8; 11]>,
    numbered: BTreeMap<(u32, [u8; 11]), u32>,
}

impl ShortNames {
    fn numbered(&mut self, base: &str, ext: &str) -> Option<[u8; 11]> {
        (1..=SUFFIX_DIGITS).find_map(|digits| {
            let stem = &base[..base.len().min(7 - digits as usize)];
            let first = 10u32.pow(digits - 1);
            let used = self
                .numbered
                .entry((digits, pack_short(stem, ext)))
                .or_default();
            let number = Some(first + *used).filter(|number| *number < first * 10)?;
            *used += 1;
            Some(pack_short(&format!("{stem}~{number}"), ext))
        })
    }
}

pub(super) fn short_name(
    name: &str,
    taken: &mut ShortNames,
) -> Result<([u8; 11], bool), FormatError> {
    let (base, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let upper = name.to_ascii_uppercase();
    if is_plain_short(&upper) {
        let (upper_base, upper_ext) = upper.rsplit_once('.').unwrap_or((&upper, ""));
        let field = pack_short(upper_base, upper_ext);
        if taken.plain.insert(field) {
            return Ok((field, upper != name));
        }
    }
    let (clean_base, clean_ext) = (short_chars(base, 8), short_chars(ext, 3));
    taken
        .numbered(&clean_base, &clean_ext)
        .map(|field| (field, true))
        .ok_or_else(|| FormatError::Name(format!("{name}: no free short name")))
}

pub(super) fn long_entries(name: &str, short: &[u8; 11]) -> Result<Vec<[u8; ENTRY]>, FormatError> {
    let mut units: Vec<u16> = name.encode_utf16().collect();
    if units.len() > MAX_NAME_UNITS || name.chars().any(|c| "\"*/:<>?\\|".contains(c) || c < ' ') {
        return Err(FormatError::Name(format!("{name}: name refused by FAT32")));
    }
    if !units.len().is_multiple_of(LONG_NAME_UNITS) {
        units.push(0);
    }
    let count = units.len().div_ceil(LONG_NAME_UNITS);
    let checksum = short_checksum(short);
    let mut entries = Vec::with_capacity(count);
    for index in (0..count).rev() {
        let mut entry = [0u8; ENTRY];
        let order = u8::try_from(index + 1).map_err(|_| FormatError::Name(name.to_owned()))?;
        entry[0] = if index + 1 == count {
            order | 0x40
        } else {
            order
        };
        entry[11] = ATTR_LONG_NAME;
        entry[13] = checksum;
        let piece = &units[index * LONG_NAME_UNITS..units.len().min((index + 1) * LONG_NAME_UNITS)];
        for (position, &slot) in LONG_NAME_SLOTS.iter().enumerate() {
            let unit = piece.get(position).copied().unwrap_or(0xFFFF);
            entry[slot..slot + 2].copy_from_slice(&unit.to_le_bytes());
        }
        entries.push(entry);
    }
    Ok(entries)
}

pub(super) fn short_entry(
    short: &[u8; 11],
    attributes: u8,
    cluster: u32,
    size: u32,
) -> [u8; ENTRY] {
    let mut entry = [0u8; ENTRY];
    entry[..11].copy_from_slice(short);
    entry[11] = attributes;
    for at in [16, 18, 24] {
        entry[at..at + 2].copy_from_slice(&FIXED_DATE.to_le_bytes());
    }
    entry[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
    entry[26..28].copy_from_slice(&((cluster & 0xFFFF) as u16).to_le_bytes());
    entry[28..32].copy_from_slice(&size.to_le_bytes());
    entry
}

pub(super) const DOT: [u8; 11] = *b".          ";
pub(super) const DOT_DOT: [u8; 11] = *b"..         ";

pub(super) type Encoded = BTreeMap<Vec<String>, Vec<Row>>;
pub(super) type PlacedDirs = BTreeMap<Vec<String>, (u32, u32)>;

pub(super) fn encode_names(children: &Children) -> Result<Encoded, FormatError> {
    let mut encoded = Encoded::new();
    for (path, list) in children {
        let mut taken = ShortNames::default();
        let mut entries = if path.is_empty() { 1 } else { 2 };
        let mut seen = BTreeSet::new();
        let mut rows = Vec::with_capacity(list.len());
        for (position, child) in list.iter().enumerate() {
            if !seen.insert(child.name.to_lowercase()) {
                return Err(FormatError::Name(format!(
                    "{}: two names FAT32 cannot tell apart",
                    child.name
                )));
            }
            let (short, needs_long) = short_name(&child.name, &mut taken)?;
            let long = if needs_long {
                long_entries(&child.name, &short)?
            } else {
                Vec::new()
            };
            entries += long.len() + 1;
            if entries > MAX_DIRECTORY_ENTRIES {
                return Err(FormatError::TooLarge(format!(
                    "/{}: more names than a FAT32 directory holds",
                    path.join("/")
                )));
            }
            rows.push((long, short, position));
        }
        encoded.insert(path.clone(), rows);
    }
    Ok(encoded)
}

fn directory_head(
    path: &[String],
    label: Option<&str>,
    placed_dirs: &PlacedDirs,
    first: u32,
) -> Vec<u8> {
    let mut bytes = Vec::new();
    if path.is_empty() {
        if let Some(label) = label {
            bytes.extend_from_slice(&short_entry(
                &fat32::label_field(Some(label)),
                ATTR_LABEL,
                0,
                0,
            ));
        }
    } else {
        let parent_first = match placed_dirs[&path[..path.len() - 1]].0 {
            ROOT_CLUSTER => 0,
            other => other,
        };
        bytes.extend_from_slice(&short_entry(&DOT, ATTR_DIRECTORY, first, 0));
        bytes.extend_from_slice(&short_entry(&DOT_DOT, ATTR_DIRECTORY, parent_first, 0));
    }
    bytes
}

pub(super) fn directory_bytes(
    label: Option<&str>,
    files: &[NewFile],
    children: &Children,
    encoded: &Encoded,
    placed_dirs: &PlacedDirs,
    placed_files: &[Placed],
) -> Result<Vec<(u32, u32, Vec<u8>)>, FormatError> {
    let mut directories = Vec::with_capacity(encoded.len());
    for (path, rows) in encoded {
        let (first, clusters) = placed_dirs[path];
        let mut bytes = directory_head(path, label, placed_dirs, first);
        let list = &children[path];
        for (long, short, position) in rows {
            for entry in long {
                bytes.extend_from_slice(entry);
            }
            let row = match &list[*position].kind {
                ChildKind::File(index) => short_entry(
                    short,
                    ATTR_ARCHIVE,
                    placed_files[*index].first_cluster,
                    narrow(files[*index].size)?,
                ),
                ChildKind::Directory(child) => {
                    short_entry(short, ATTR_DIRECTORY, placed_dirs[child].0, 0)
                }
            };
            bytes.extend_from_slice(&row);
        }
        directories.push((first, clusters, bytes));
    }
    Ok(directories)
}
