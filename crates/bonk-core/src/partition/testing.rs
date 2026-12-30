// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;
use crate::bytes::{put_u32, put_u64};

pub use crate::format::table::{GUID_ESP as ESP, GUID_LINUX as LINUX};

fn entry(index: u8, kind: [u8; 16], first: u64, last: u64) -> [u8; 128] {
    let mut entry = [0u8; 128];
    entry[..16].copy_from_slice(&kind);
    entry[16..32].copy_from_slice(&[index; 16]);
    put_u64(&mut entry, 32, first);
    put_u64(&mut entry, 40, last);
    entry
}

struct Lbas {
    my: u64,
    alternate: u64,
    entries: u64,
}

fn put_header(header: &mut [u8], sectors: u64, lbas: &Lbas, table: &[u8]) {
    header[..8].copy_from_slice(GPT_SIGNATURE);
    put_u32(header, 8, 0x0001_0000);
    put_u32(header, 12, 92);
    put_u64(header, 24, lbas.my);
    put_u64(header, 32, lbas.alternate);
    put_u64(header, 40, 34);
    put_u64(header, 48, sectors - 34);
    header[56..72].copy_from_slice(&[0xD1; 16]);
    put_u64(header, 72, lbas.entries);
    put_u32(header, 80, u32::try_from(table.len() / 128).unwrap_or(0));
    put_u32(header, 84, 128);
    put_u32(header, 88, crc32(table));
    let crc = crc32(&header[..92]);
    put_u32(header, 16, crc);
}

pub fn reseal(disk: &mut [u8], lba: u64) {
    let sized = |start: u64, len: u64| -> Option<std::ops::Range<usize>> {
        let end = usize::try_from(start.checked_add(len)?).ok()?;
        Some(usize::try_from(start).ok()?..end).filter(|range| range.end <= disk.len())
    };
    let Some(header) = lba.checked_mul(512).and_then(|start| sized(start, 512)) else {
        return;
    };
    let fields = &disk[header.clone()];
    let len = u64::from(u32_le(fields, 80)) * u64::from(u32_le(fields, 84));
    let entries = u64_le(fields, 72).checked_mul(512);
    let size = u32_le(fields, 12) as usize;
    if let Some(table) = entries.and_then(|start| sized(start, len)) {
        let crc = crc32(&disk[table]);
        put_u32(&mut disk[header.clone()], 88, crc);
    }
    if (92..=512).contains(&size) {
        let header = &mut disk[header];
        put_u32(header, 16, 0);
        let crc = crc32(&header[..size]);
        put_u32(header, 16, crc);
    }
}

pub fn crowded_gpt(count: u64, kind: [u8; 16], range: impl Fn(u64) -> (u64, u64)) -> Vec<u8> {
    let table: Vec<u8> = (0..count)
        .flat_map(|index| {
            let (first, last) = range(index);
            entry(1, kind, first, last)
        })
        .collect();
    let mut head = vec![0u8; 1 << 20];
    let lbas = Lbas {
        my: 1,
        alternate: 2047,
        entries: 2,
    };
    put_header(&mut head[512..1024], 2048, &lbas, &table);
    head[1024..1024 + table.len()].copy_from_slice(&table);
    head
}

pub fn gpt_image(sectors: u64, parts: &[(u64, u64, [u8; 16], &str)]) -> Vec<u8> {
    let bs = 512usize;
    let mut img = vec![0u8; usize::try_from(sectors).unwrap_or(0) * bs];
    img[446 + 4] = MBR_PROTECTIVE;
    put_u32(&mut img, 446 + 8, 1);
    put_u32(
        &mut img,
        446 + 12,
        u32::try_from(sectors - 1).unwrap_or(u32::MAX),
    );
    img[510] = 0x55;
    img[511] = 0xAA;
    let mut table = vec![0u8; 128 * 128];
    for (i, (first, last, kind, name)) in parts.iter().enumerate() {
        let e = &mut table[i * 128..(i + 1) * 128];
        e.copy_from_slice(&entry(i as u8 + 1, *kind, *first, *last));
        for (j, unit) in name.encode_utf16().enumerate() {
            e[56 + j * 2..58 + j * 2].copy_from_slice(&unit.to_le_bytes());
        }
    }
    let total = usize::try_from(sectors).unwrap_or(0);
    let last = total - 1;
    for (at, lbas) in [
        (
            1,
            Lbas {
                my: 1,
                alternate: sectors - 1,
                entries: 2,
            },
        ),
        (
            last,
            Lbas {
                my: sectors - 1,
                alternate: 1,
                entries: sectors - 33,
            },
        ),
    ] {
        put_header(&mut img[at * bs..(at + 1) * bs], sectors, &lbas, &table);
    }
    img[2 * bs..2 * bs + table.len()].copy_from_slice(&table);
    let backup_table = total - 33;
    img[backup_table * bs..backup_table * bs + table.len()].copy_from_slice(&table);
    img
}
