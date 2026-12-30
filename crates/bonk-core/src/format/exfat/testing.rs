// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::read::Reader;
use super::{ENTRY, ENTRY_FILE, ENTRY_NAME, NAME_UNITS, checksum16};
use crate::block::BlockDevice;
use crate::bytes::{put_u32, put_u64};
use crate::format::FormatError;
use crate::read_at::read_range;

pub fn edit_root(
    dev: &mut dyn BlockDevice,
    first_lba: u64,
    sectors: u64,
    edit: impl FnOnce(&mut [u8]),
) -> Result<(), FormatError> {
    let reader = Reader::open(dev, first_lba, sectors)?;
    let (offset, len) = (reader.offset(reader.root()), reader.cluster_bytes());
    let mut root = read_range(dev, offset, len)?;
    edit(&mut root);
    reseal(&mut root);
    dev.write_at(offset, &root)?;
    Ok(())
}

fn sets(directory: &[u8]) -> Vec<std::ops::Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < directory.len() {
        let end = at + (1 + usize::from(directory[at + 1])) * ENTRY;
        if directory[at] == ENTRY_FILE && end >= at + 3 * ENTRY && end <= directory.len() {
            found.push(at..end);
            at = end;
        } else {
            at += ENTRY;
        }
    }
    found
}

fn reseal(directory: &mut [u8]) {
    for set in sets(directory) {
        let set = &mut directory[set];
        let sum = checksum16(set, &[2, 3]);
        set[2..4].copy_from_slice(&sum.to_le_bytes());
    }
}

pub fn place(root: &mut [u8], name: &str, first_cluster: u32, length: u64) {
    let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let start = &units[..units.len().min(NAME_UNITS * 2)];
    for set in sets(root) {
        let set = &mut root[set];
        let first_name = &set[2 * ENTRY..];
        if first_name[0] == ENTRY_NAME && first_name[2..].starts_with(start) {
            put_u32(set, ENTRY + 20, first_cluster);
            put_u64(set, ENTRY + 8, length);
            put_u64(set, ENTRY + 24, length);
        }
    }
}
