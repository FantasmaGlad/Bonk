use std::sync::Arc;

use super::*;
use crate::read_at::ReadAt;

const MIB: usize = 1 << 20;
const TABLE_AT: usize = 2 * MIB;
const METADATA_AT: usize = 3 * MIB;
const ITEMS_AT: usize = 64 << 10;

struct Bytes(Vec<u8>);

impl ReadAt for Bytes {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.0.read_exact_at(offset, buf)
    }
}

fn seal(record: &mut [u8]) {
    record[4..8].fill(0);
    let mut crc = u32::MAX;
    for byte in record.iter() {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0x82F6_3B78 & 0u32.wrapping_sub(crc & 1));
        }
    }
    record[4..8].copy_from_slice(&(!crc).to_le_bytes());
}

fn reseal(bytes: &mut [u8]) {
    for at in HEADERS {
        seal(&mut bytes[at as usize..][..HEADER_LEN]);
    }
    for at in REGIONS {
        seal(&mut bytes[at as usize..][..REGIONS_LEN]);
    }
}

/// Blocks of 1 MiB; blocks of zeros are left out. `sector` sets how often the table skips a bitmap entry.
fn disk(image: &[u8], sector: u32) -> Vec<u8> {
    let mut out = vec![0u8; 4 * MIB];
    out[..8].copy_from_slice(MAGIC);
    for (index, at) in HEADERS.into_iter().enumerate() {
        let header = &mut out[at as usize..][..HEADER_LEN];
        header[..4].copy_from_slice(b"head");
        header[8..16].copy_from_slice(&(7 + index as u64).to_le_bytes());
        header[66] = 1;
    }
    for at in REGIONS {
        let table = &mut out[at as usize..][..REGIONS_LEN];
        table[..4].copy_from_slice(b"regi");
        table[8..12].copy_from_slice(&2u32.to_le_bytes());
        for (index, (id, start)) in [(BAT, TABLE_AT), (METADATA, METADATA_AT)]
            .iter()
            .enumerate()
        {
            let entry = &mut table[16 + index * ENTRY_LEN..][..ENTRY_LEN];
            entry[..16].copy_from_slice(id);
            entry[16..24].copy_from_slice(&(*start as u64).to_le_bytes());
            entry[24..28].copy_from_slice(&(MIB as u32).to_le_bytes());
            entry[28..32].copy_from_slice(&1u32.to_le_bytes());
        }
    }
    let metadata = &mut out[METADATA_AT..];
    metadata[..8].copy_from_slice(b"metadata");
    metadata[10] = 3;
    let mut parameters = (MIB as u32).to_le_bytes().to_vec();
    parameters.extend(0u32.to_le_bytes());
    let items = [
        (FILE_PARAMETERS, parameters),
        (DISK_SIZE, (image.len() as u64).to_le_bytes().to_vec()),
        (LOGICAL_SECTOR, sector.to_le_bytes().to_vec()),
    ];
    for (index, (id, value)) in items.iter().enumerate() {
        let at = ITEMS_AT + index * 8;
        let entry = &mut metadata[32 + index * ENTRY_LEN..][..ENTRY_LEN];
        entry[..16].copy_from_slice(id);
        entry[16..20].copy_from_slice(&(at as u32).to_le_bytes());
        entry[20..24].copy_from_slice(&(value.len() as u32).to_le_bytes());
        entry[24..28].copy_from_slice(&REQUIRED_ITEM.to_le_bytes());
        metadata[at..at + value.len()].copy_from_slice(value);
    }
    let ratio = ((u64::from(sector) << 23) / MIB as u64) as usize;
    for (index, block) in image.chunks(MIB).enumerate() {
        if block.iter().all(|byte| *byte == 0) {
            continue;
        }
        let entry = (out.len() as u64) | PRESENT;
        out[TABLE_AT + (index + index / ratio) * 8..][..8].copy_from_slice(&entry.to_le_bytes());
        out.extend(block);
        out.resize(out.len().next_multiple_of(MIB), 0);
    }
    reseal(&mut out);
    out
}

fn image() -> Vec<u8> {
    let mut image: Vec<u8> = (0..5 * MIB + 4096)
        .map(|i| (i / 97 % 251) as u8 | 1)
        .collect();
    image[MIB..3 * MIB].fill(0);
    image
}

fn read(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let len = bytes.len() as u64;
    let mut opened = source(Arc::new(Bytes(bytes)), len).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    opened
        .reader
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    assert_eq!(opened.output_len, Some(out.len() as u64));
    assert_eq!(opened.format, Format::Vhdx);
    Ok(out)
}

fn refusal(bytes: Vec<u8>) -> String {
    read(bytes).err().unwrap_or_default()
}

fn patched(at: usize, value: &[u8]) -> Vec<u8> {
    let mut bytes = disk(&image(), 512);
    bytes[at..at + value.len()].copy_from_slice(value);
    reseal(&mut bytes);
    bytes
}

#[test]
fn disk_read_through_its_block_table() {
    let image = image();
    let bytes = disk(&image, 512);
    assert!(bytes.len() < 4 * MIB + image.len());
    assert_eq!(read(bytes).as_deref(), Ok(&image[..]));
}

#[test]
fn bitmap_entries_of_the_table_are_skipped() {
    let present = |mib: u64| mib << 20 | PRESENT;
    let mut blocks = Blocks {
        source: Arc::new(Bytes(vec![7u8; 4 * MIB])),
        len: 4 * MIB as u64,
        table: vec![present(1), present(2), 0, present(3)],
        block: MIB as u64,
        ratio: 2,
        size: 3 * MIB as u64,
        position: 0,
    };
    let mut out = Vec::new();
    assert!(blocks.read_to_end(&mut out).is_ok());
    assert_eq!(out, vec![7u8; 3 * MIB]);
}

#[test]
fn newest_valid_header_decides_and_one_damaged_copy_is_skipped() {
    let image = image();
    let mut logged = disk(&image, 512);
    logged[(128 << 10) + 48] = 1;
    reseal(&mut logged);
    assert!(refusal(logged.clone()).contains("was not closed"));
    logged[(128 << 10) + 100] ^= 1;
    assert_eq!(read(logged).as_deref(), Ok(&image[..]));
    let mut one_table = disk(&image, 512);
    one_table[(192 << 10) + 300] ^= 1;
    assert_eq!(read(one_table).as_deref(), Ok(&image[..]));
}

#[test]
fn unreadable_disks_are_refused_with_their_reason() {
    let parameters = METADATA_AT + ITEMS_AT;
    let unknown = METADATA_AT + 32 + 2 * ENTRY_LEN;
    let mut no_copy = disk(&image(), 512);
    no_copy[(64 << 10) + 200] ^= 1;
    no_copy[(128 << 10) + 200] ^= 1;
    let cases = [
        (
            patched(parameters + 4, &HAS_PARENT.to_le_bytes()),
            "only the changes to another disk",
        ),
        (
            patched(unknown, &[0xEE; 16]),
            "a feature Bonk does not know",
        ),
        (
            patched((192 << 10) + 16, &[0xEE; 16]),
            "a region Bonk does not know",
        ),
        (
            patched(parameters, &(3u32 << 20).to_le_bytes()),
            "block size out of bounds",
        ),
        (
            patched(parameters, &(1u32 << 10).to_le_bytes()),
            "block size out of bounds",
        ),
        (
            patched(parameters + 16, &520u32.to_le_bytes()),
            "sector size out of bounds",
        ),
        (
            patched(parameters + 8, &(1u64 << 60).to_le_bytes()),
            "block table out of bounds",
        ),
        (patched(0, b"vhdxfilf"), "no valid header"),
        (no_copy, "no valid header"),
        (patched(METADATA_AT, b"metadatb"), "no metadata table"),
        (vec![0u8; 100], "image unreadable"),
    ];
    for (bytes, expected) in cases {
        let error = refusal(bytes);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn blocks_pointing_outside_the_file_are_errors() {
    let far = ((1u64 << 40) | PRESENT).to_le_bytes();
    assert!(refusal(patched(TABLE_AT, &far)).contains("block beyond the end"));
    let last = (u64::MAX << 20 | PRESENT).to_le_bytes();
    assert!(refusal(patched(TABLE_AT + 3 * 8, &last)).contains("block beyond the end"));
    let partly = ((4 * MIB as u64) | PARTLY_PRESENT).to_le_bytes();
    assert!(refusal(patched(TABLE_AT, &partly)).contains("differencing disk"));
    for state in [4u64, 5] {
        let error = refusal(patched(TABLE_AT, &state.to_le_bytes()));
        assert!(error.contains("unknown state"), "{error}");
    }
}

#[test]
fn no_flipped_table_byte_panics() {
    let whole = disk(&image(), 512);
    let ranges = (192 << 10..(192 << 10) + 96)
        .chain(METADATA_AT..METADATA_AT + 160)
        .chain(METADATA_AT + ITEMS_AT..METADATA_AT + ITEMS_AT + 24)
        .chain(TABLE_AT..TABLE_AT + 48);
    for at in ranges.step_by(3) {
        let mut bytes = whole.clone();
        bytes[at] ^= 0xFF;
        reseal(&mut bytes);
        let _ = read(bytes);
    }
}
