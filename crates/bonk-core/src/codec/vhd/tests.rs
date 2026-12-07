use std::io::Read;
use std::sync::Arc;

use super::*;
use crate::read_at::ReadAt;

const BLOCK: usize = 4096;

struct Bytes(Vec<u8>);

impl ReadAt for Bytes {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.0.read_exact_at(offset, buf)
    }
}

fn sealed(mut record: Vec<u8>, at: usize) -> Vec<u8> {
    let sum = record
        .iter()
        .fold(0u32, |sum, byte| sum.wrapping_add(u32::from(*byte)));
    record[at..at + 4].copy_from_slice(&(!sum).to_be_bytes());
    record
}

fn footer(size: u64, kind: u32) -> Vec<u8> {
    let mut out = vec![0u8; 512];
    out[..8].copy_from_slice(b"conectix");
    out[12..16].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    let data = if kind == 2 { u64::MAX } else { 512 };
    out[16..24].copy_from_slice(&data.to_be_bytes());
    out[40..48].copy_from_slice(&size.to_be_bytes());
    out[48..56].copy_from_slice(&size.to_be_bytes());
    out[60..64].copy_from_slice(&kind.to_be_bytes());
    sealed(out, 64)
}

fn fixed(image: &[u8]) -> Vec<u8> {
    [image, &footer(image.len() as u64, 2)].concat()
}

/// Blocks of zeros are left out of the file, as a dynamic disk leaves the blocks never written.
fn dynamic(image: &[u8], kind: u32) -> Vec<u8> {
    let blocks: Vec<&[u8]> = image.chunks(BLOCK).collect();
    let mut header = vec![0u8; 1024];
    header[..8].copy_from_slice(b"cxsparse");
    header[8..16].copy_from_slice(&u64::MAX.to_be_bytes());
    header[16..24].copy_from_slice(&1536u64.to_be_bytes());
    header[28..32].copy_from_slice(&(blocks.len() as u32).to_be_bytes());
    header[32..36].copy_from_slice(&(BLOCK as u32).to_be_bytes());
    let table_len = (blocks.len() * 4).next_multiple_of(512);
    let mut table = Vec::new();
    let mut data = Vec::new();
    for block in blocks {
        if block.iter().all(|byte| *byte == 0) {
            table.extend(u32::MAX.to_be_bytes());
            continue;
        }
        let sector = (1536 + table_len + data.len()) / 512;
        table.extend((sector as u32).to_be_bytes());
        data.extend([0xFFu8; 512]);
        data.extend(block);
        data.resize(data.len().next_multiple_of(512), 0);
    }
    table.resize(table_len, 0xFF);
    let end = footer(image.len() as u64, kind);
    [&end[..], &sealed(header, 36), &table, &data, &end].concat()
}

fn image() -> Vec<u8> {
    let mut image: Vec<u8> = (0..10 * BLOCK + 700)
        .map(|i| (i * 7 % 251) as u8 | 1)
        .collect();
    image[BLOCK..3 * BLOCK].fill(0);
    image[6 * BLOCK..7 * BLOCK].fill(0);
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
    assert_eq!(opened.format, Format::Vhd);
    Ok(out)
}

fn refusal(bytes: Vec<u8>) -> String {
    read(bytes).err().unwrap_or_default()
}

#[test]
fn fixed_and_dynamic_disks_give_the_image() {
    let image = image();
    assert_eq!(read(fixed(&image)).as_deref(), Ok(&image[..]));
    let packed = dynamic(&image, 3);
    assert!(packed.len() < image.len());
    assert_eq!(read(packed).as_deref(), Ok(&image[..]));
}

#[test]
fn footer_recognized_by_its_name_and_checksum() {
    let mut sector = [0u8; 512];
    sector.copy_from_slice(&footer(1 << 20, 2));
    assert!(is_footer(&sector));
    sector[100] ^= 1;
    assert!(!is_footer(&sector));
    assert!(!is_footer(&[0u8; 512]));
}

#[test]
fn unreadable_disks_are_refused_with_their_reason() {
    let image = image();
    let mut oversized = image.clone();
    oversized.extend(footer(image.len() as u64 + 1, 2));
    let mut no_header = dynamic(&image, 3);
    no_header[512] ^= 0xFF;
    let cases = [
        (dynamic(&image, 4), "differencing VHD"),
        (dynamic(&image, 9), "unknown disk type"),
        (oversized, "disk larger than its file"),
        (no_header, "no dynamic disk header"),
        (image.clone(), "no footer"),
        (vec![0u8; 100], "no footer"),
    ];
    for (bytes, expected) in cases {
        let error = refusal(bytes);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn tables_pointing_outside_the_file_are_errors() {
    let image = image();
    let whole = dynamic(&image, 3);
    let patched = |at: usize, value: u32, seal: bool| {
        let mut bytes = whole.clone();
        bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
        if seal {
            bytes[512 + 36..512 + 40].fill(0);
            let header = sealed(bytes[512..1536].to_vec(), 36);
            bytes[512..1536].copy_from_slice(&header);
        }
        bytes
    };
    let cases = [
        (
            patched(1536, 0x00FF_FFFF, false),
            "block beyond the end of the file",
        ),
        (patched(512 + 28, 2, true), "block table out of bounds"),
        (
            patched(512 + 28, u32::MAX, true),
            "block table out of bounds",
        ),
        (
            patched(512 + 32, 3000, true),
            "block size not a power of two",
        ),
        (
            patched(512 + 20, u32::MAX, true),
            "block table out of bounds",
        ),
    ];
    for (bytes, expected) in cases {
        let error = refusal(bytes);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn no_flipped_header_byte_panics() {
    let whole = dynamic(&image(), 3);
    for at in (0..1536 + 512).chain(whole.len() - 512..whole.len()) {
        let mut bytes = whole.clone();
        bytes[at] ^= 0xFF;
        let _ = read(bytes);
    }
}
