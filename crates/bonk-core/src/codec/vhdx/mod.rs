use std::io::{self, Read};

use super::window::Positional;
use super::{CodecError, Format, Source};

pub(super) const MAGIC: &[u8; 8] = b"vhdxfile";
const HEADERS: [u64; 2] = [64 << 10, 128 << 10];
const HEADER_LEN: usize = 4096;
const REGIONS: [u64; 2] = [192 << 10, 256 << 10];
const REGIONS_LEN: usize = 64 << 10;
const ENTRY_LEN: usize = 32;
const MAX_METADATA: u64 = 1 << 20;
const MIN_BLOCK: u64 = 1 << 20;
const MAX_BLOCK: u64 = 256 << 20;
/// 64 MiB of entries: blocks of the smallest size then map 8 TiB.
const MAX_BLOCKS: u64 = (64 << 20) / 8;
const HAS_PARENT: u32 = 1 << 1;
const REQUIRED_ITEM: u32 = 1 << 2;
const NOT_PRESENT: u64 = 0;
const UNMAPPED: u64 = 3;
const PRESENT: u64 = 6;
const PARTLY_PRESENT: u64 = 7;

const BAT: [u8; 16] = guid(
    0x2DC2_7766,
    0xF623,
    0x4200,
    [0x9D, 0x64, 0x11, 0x5E, 0x9B, 0xFD, 0x4A, 0x08],
);
const METADATA: [u8; 16] = guid(
    0x8B7C_A206,
    0x4790,
    0x4B9A,
    [0xB8, 0xFE, 0x57, 0x5F, 0x05, 0x0F, 0x88, 0x6E],
);
const FILE_PARAMETERS: [u8; 16] = guid(
    0xCAA1_6737,
    0xFA36,
    0x4D43,
    [0xB3, 0xB6, 0x33, 0xF0, 0xAA, 0x44, 0xE7, 0x6B],
);
const DISK_SIZE: [u8; 16] = guid(
    0x2FA5_4224,
    0xCD1B,
    0x4876,
    [0xB2, 0x11, 0x5D, 0xBE, 0xD8, 0x3B, 0xF4, 0xB8],
);
const PHYSICAL_SECTOR: [u8; 16] = guid(
    0xCDA3_48C7,
    0x445D,
    0x4471,
    [0x9C, 0xC9, 0xE9, 0x88, 0x52, 0x51, 0xC5, 0x56],
);
const PAGE_83: [u8; 16] = guid(
    0xBECA_12AB,
    0xB2E6,
    0x4523,
    [0x93, 0xEF, 0xC3, 0x09, 0xE0, 0x00, 0xC7, 0x46],
);
const LOGICAL_SECTOR: [u8; 16] = guid(
    0x8141_BF1D,
    0xA96F,
    0x4709,
    [0xBA, 0x47, 0xF2, 0x33, 0xA8, 0xFA, 0xAB, 0x5F],
);

/// A GUID as the file stores it: its first three fields little-endian.
const fn guid(a: u32, b: u16, c: u16, rest: [u8; 8]) -> [u8; 16] {
    let (a, b, c) = (a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes());
    [
        a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], rest[0], rest[1], rest[2], rest[3],
        rest[4], rest[5], rest[6], rest[7],
    ]
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("vhdx: {what}"))
}

fn refused(why: &str) -> CodecError {
    CodecError::Archive(format!("vhdx disk {why}"))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from(u32_at(bytes, at)) | u64::from(u32_at(bytes, at + 4)) << 32
}

/// CRC-32C of `record`, its own checksum at bytes 4 to 7 counted as zeros.
fn checksum_holds(record: &[u8]) -> bool {
    let mut crc = u32::MAX;
    for (index, byte) in record.iter().enumerate() {
        crc ^= u32::from(if (4..8).contains(&index) { 0 } else { *byte });
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0x82F6_3B78 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc == u32_at(record, 4)
}

/// Each structure is stored twice; the copy with a wrong name or checksum is skipped.
fn copies(source: &Positional, at: [u64; 2], len: usize, name: &[u8; 4]) -> Vec<Vec<u8>> {
    at.into_iter()
        .filter_map(|at| {
            let mut bytes = vec![0u8; len];
            source.read_exact_at(at, &mut bytes).ok()?;
            (bytes.starts_with(name) && checksum_holds(&bytes)).then_some(bytes)
        })
        .collect()
}

fn region(table: &[u8], wanted: &[u8; 16]) -> Result<(u64, u64), CodecError> {
    let count = usize::try_from(u32_at(table, 8)).unwrap_or(usize::MAX);
    let mut found = None;
    for entry in table[16..].as_chunks::<ENTRY_LEN>().0.iter().take(count) {
        if entry.starts_with(wanted) {
            found = Some((u64_at(entry, 16), u64::from(u32_at(entry, 24))));
        } else if !entry.starts_with(&BAT)
            && !entry.starts_with(&METADATA)
            && u32_at(entry, 28) != 0
        {
            return Err(refused("has a region Bonk does not know"));
        }
    }
    found.ok_or_else(|| invalid("region missing").into())
}

struct Layout {
    block: u64,
    size: u64,
    sector: u64,
}

fn layout(source: &Positional, at: u64, len: u64) -> Result<Layout, CodecError> {
    if !(64..=MAX_METADATA).contains(&len) {
        return Err(invalid("metadata out of bounds").into());
    }
    let mut bytes = vec![0u8; usize::try_from(len).map_err(|_| invalid("metadata out of bounds"))?];
    source.read_exact_at(at, &mut bytes)?;
    if !bytes.starts_with(b"metadata") {
        return Err(invalid("no metadata table").into());
    }
    let count = usize::from(u16::from_le_bytes([bytes[10], bytes[11]]));
    let (mut block, mut size, mut sector) = (None, None, None);
    for entry in bytes[32..].as_chunks::<ENTRY_LEN>().0.iter().take(count) {
        let start = usize::try_from(u32_at(entry, 16)).unwrap_or(usize::MAX);
        let item = bytes.get(start..start.saturating_add(8));
        let item4 = bytes.get(start..start.saturating_add(4));
        let cut = || invalid("metadata item cut short");
        if entry.starts_with(&FILE_PARAMETERS) {
            let item = item.ok_or_else(cut)?;
            if u32_at(item, 4) & HAS_PARENT != 0 {
                return Err(refused(
                    "holds only the changes to another disk: merge it into its parent first",
                ));
            }
            block = Some(u64::from(u32_at(item, 0)));
        } else if entry.starts_with(&DISK_SIZE) {
            size = Some(u64_at(item.ok_or_else(cut)?, 0));
        } else if entry.starts_with(&LOGICAL_SECTOR) {
            sector = Some(u64::from(u32_at(item4.ok_or_else(cut)?, 0)));
        } else if u32_at(entry, 24) & REQUIRED_ITEM != 0
            && !entry.starts_with(&PHYSICAL_SECTOR)
            && !entry.starts_with(&PAGE_83)
        {
            return Err(refused("needs a feature Bonk does not know"));
        }
    }
    match (block, size, sector) {
        (Some(block), Some(size), Some(sector)) => Ok(Layout {
            block,
            size,
            sector,
        }),
        _ => Err(invalid("metadata item missing").into()),
    }
}

/// The header with the highest sequence number is the current one.
fn require_closed(source: &Positional) -> Result<(), CodecError> {
    let mut ident = [0u8; 8];
    source.read_exact_at(0, &mut ident)?;
    let header = copies(source, HEADERS, HEADER_LEN, b"head")
        .into_iter()
        .max_by_key(|header| u64_at(header, 8))
        .filter(|_| &ident == MAGIC)
        .ok_or_else(|| invalid("no valid header"))?;
    if header[48..64].iter().any(|byte| *byte != 0) {
        return Err(refused(
            "was not closed, its last writes wait in its log: open and close it in its hypervisor first",
        ));
    }
    Ok(())
}

/// Entries of the block table and how many blocks lie between two sector bitmap entries.
fn block_table(
    source: &Positional,
    len: u64,
    (at, table_len): (u64, u64),
    found: &Layout,
) -> Result<(Vec<u64>, u64), CodecError> {
    if !found.block.is_power_of_two() || !(MIN_BLOCK..=MAX_BLOCK).contains(&found.block) {
        return Err(invalid("block size out of bounds").into());
    }
    if found.sector != 512 && found.sector != 4096 {
        return Err(invalid("sector size out of bounds").into());
    }
    let out_of_bounds = || invalid("block table out of bounds");
    let ratio = (found.sector << 23) / found.block;
    let blocks = found.size.div_ceil(found.block);
    let entries = blocks + blocks.saturating_sub(1) / ratio;
    let fits = at.checked_add(entries * 8).is_some_and(|end| end <= len);
    if blocks > MAX_BLOCKS || entries * 8 > table_len || !fits {
        return Err(out_of_bounds().into());
    }
    let mut bytes = vec![0u8; usize::try_from(entries * 8).map_err(|_| out_of_bounds())?];
    source.read_exact_at(at, &mut bytes)?;
    let table = bytes.as_chunks::<8>().0.iter();
    Ok((
        table.map(|entry| u64::from_le_bytes(*entry)).collect(),
        ratio,
    ))
}

/// The disk of a VHDX file, fixed or dynamic, as a stream of its blocks, absent ones as zeros.
///
/// # Errors
/// No valid header, a log to replay, a differencing disk, or tables that point outside the file.
pub fn source(source: Positional, len: u64) -> Result<Source, CodecError> {
    require_closed(&source)?;
    let regions = copies(&source, REGIONS, REGIONS_LEN, b"regi")
        .into_iter()
        .next()
        .ok_or_else(|| invalid("no valid region table"))?;
    let (metadata_at, metadata_len) = region(&regions, &METADATA)?;
    let found = layout(&source, metadata_at, metadata_len)?;
    let (table, ratio) = block_table(&source, len, region(&regions, &BAT)?, &found)?;
    Ok(Source {
        reader: Box::new(Blocks {
            source,
            len,
            table,
            block: found.block,
            ratio,
            size: found.size,
            position: 0,
        }),
        format: Format::Vhdx,
        output_len: Some(found.size),
    })
}

struct Blocks {
    source: Positional,
    len: u64,
    table: Vec<u64>,
    block: u64,
    ratio: u64,
    size: u64,
    position: u64,
}

impl Read for Blocks {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let within = self.position % self.block;
        let left = (self.block - within).min(self.size - self.position);
        let n = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        if n == 0 {
            return Ok(0);
        }
        let block = self.position / self.block;
        let index = usize::try_from(block + block / self.ratio).unwrap_or(usize::MAX);
        let entry = self.table.get(index).copied().unwrap_or(0);
        match entry & 7 {
            PRESENT => {
                let at = (entry >> 20 << 20)
                    .checked_add(within)
                    .filter(|at| at.checked_add(n as u64).is_some_and(|end| end <= self.len))
                    .ok_or_else(|| invalid("block beyond the end of the file"))?;
                self.source.read_exact_at(at, &mut buf[..n])?;
            }
            PARTLY_PRESENT => return Err(invalid("block of a differencing disk")),
            NOT_PRESENT..=UNMAPPED => buf[..n].fill(0),
            _ => return Err(invalid("block in an unknown state")),
        }
        self.position += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests;
