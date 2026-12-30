// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::Read;
use std::sync::Arc;

use super::*;
use crate::codec::testing::Bytes;
use crate::partition::crc32;

const LZMA2_ARCHIVE: &[u8] = include_bytes!("fixtures/lzma2.7z");
const LZMA_ARCHIVE: &[u8] = include_bytes!("fixtures/lzma.7z");
const COPY_ARCHIVE: &[u8] = include_bytes!("fixtures/copy.7z");
const SOLID_ARCHIVE: &[u8] = include_bytes!("fixtures/solid.7z");
const EMPTY_ARCHIVE: &[u8] = include_bytes!("fixtures/empty.7z");
const ENCRYPTED: &[u8] = include_bytes!("fixtures/encrypted.7z");
const ENCRYPTED_HEADER: &[u8] = include_bytes!("fixtures/encrypted-header.7z");
const CHAIN: &[u8] = include_bytes!("fixtures/chain.7z");
const PPMD: &[u8] = include_bytes!("fixtures/ppmd.7z");

fn pattern(len: usize, seed: usize) -> Vec<u8> {
    (0..len)
        .map(|i| ((i / 64 % 7) * 3 + i % 3 + seed) as u8)
        .collect()
}

fn read(bytes: &[u8], wanted: Option<&str>) -> Result<Vec<u8>, String> {
    let len = bytes.len() as u64;
    let mut opened =
        source(Arc::new(Bytes(bytes.to_vec())), len, wanted).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    opened
        .reader
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    assert_eq!(opened.output_len, Some(out.len() as u64));
    assert_eq!(opened.format, Format::SevenZip);
    Ok(out)
}

fn refusal(bytes: &[u8], wanted: Option<&str>) -> String {
    read(bytes, wanted).err().unwrap_or_default()
}

#[test]
fn image_read_whatever_its_method() {
    assert_eq!(read(LZMA2_ARCHIVE, None), Ok(pattern(40_000, 0)));
    assert_eq!(read(LZMA_ARCHIVE, None), Ok(pattern(40_000, 0)));
    assert_eq!(read(COPY_ARCHIVE, None), Ok(pattern(3_000, 2)));
}

#[test]
fn solid_archive_needs_the_image_named_and_reads_any_of_its_files() {
    let error = refusal(SOLID_ARCHIVE, None);
    assert!(
        error.contains("several files, name the image among dir/notes.txt, disk.img"),
        "{error}"
    );
    assert_eq!(
        read(SOLID_ARCHIVE, Some("second.img")),
        Ok(pattern(30_000, 1))
    );
    assert_eq!(
        read(SOLID_ARCHIVE, Some("disk.img")),
        Ok(pattern(40_000, 0))
    );
    assert_eq!(
        read(SOLID_ARCHIVE, Some("readme.txt")),
        Ok(b"two images\n".to_vec())
    );
    let error = refusal(SOLID_ARCHIVE, Some("dir"));
    assert!(
        error.contains("no file named dir in the archive"),
        "{error}"
    );
}

#[test]
fn empty_file_reads_as_nothing() {
    assert_eq!(read(EMPTY_ARCHIVE, None), Ok(Vec::new()));
}

#[test]
fn unreadable_images_are_refused_with_their_reason() {
    for (bytes, expected) in [
        (
            ENCRYPTED,
            "disk.img is encrypted: extract it with a system tool",
        ),
        (ENCRYPTED_HEADER, "the archive is encrypted"),
        (
            CHAIN,
            "disk.img is packed by a chain of methods Bonk does not read",
        ),
        (PPMD, "disk.img is packed by a method Bonk does not read"),
    ] {
        let error = refusal(bytes, None);
        assert!(error.contains(expected), "{error}");
    }
}

fn with_coder(archive: &[u8], coder: &[u8], at: usize, properties: &[u8]) -> Vec<u8> {
    let mut bytes = archive.to_vec();
    let header = 32 + u64_at(&bytes, 12) as usize;
    let size = u64_at(&bytes, 20) as usize;
    let found = bytes[header..header + size]
        .windows(coder.len())
        .position(|window| window == coder)
        .map(|found| header + found + coder.len() + at);
    if let Some(start) = found {
        bytes[start..start + properties.len()].copy_from_slice(properties);
    }
    let crc = crc32(&bytes[header..header + size]);
    bytes[28..32].copy_from_slice(&crc.to_le_bytes());
    let start = crc32(&bytes[12..32]);
    bytes[8..12].copy_from_slice(&start.to_le_bytes());
    bytes
}

fn with_lzma2_dictionary(byte: u8) -> Vec<u8> {
    with_coder(LZMA2_ARCHIVE, &[0x21, 0x21, 0x01], 0, &[byte])
}

#[test]
fn dictionary_is_bounded_before_allocation() {
    let error = refusal(&with_lzma2_dictionary(40), None);
    assert!(error.contains("needs a dictionary larger than"), "{error}");
    let error = refusal(&with_lzma2_dictionary(41), None);
    assert!(error.contains("wrong LZMA2 dictionary size"), "{error}");
    assert_eq!(
        read(&with_lzma2_dictionary(20), None),
        Ok(pattern(40_000, 0))
    );
}

#[test]
fn property_given_twice_is_refused() {
    let once = testing::empty_image(&testing::EMPTY_FILE);
    assert_eq!(read(&once, None), Ok(Vec::new()));
    let twice = testing::empty_image(&testing::EMPTY_FILE.repeat(2));
    for bytes in [twice, testing::repeated_checksums(2, 2)] {
        let error = refusal(&bytes, None);
        assert!(error.contains("property given twice"), "{error}");
    }
}

#[test]
fn padding_given_twice_is_read() {
    let padded = [&testing::DUMMY[..], &testing::EMPTY_FILE, &testing::DUMMY].concat();
    assert_eq!(read(&testing::empty_image(&padded), None), Ok(Vec::new()));
}

fn with_lzma_dictionary(kib: u32) -> Vec<u8> {
    let coder = [0x23, 0x03, 0x01, 0x01, 0x05];
    with_coder(LZMA_ARCHIVE, &coder, 1, &(kib * 1024).to_le_bytes())
}

#[test]
fn lzma_dictionary_is_bounded_before_allocation() {
    let error = refusal(&with_lzma_dictionary(DICTIONARY_MEMORY_KIB), None);
    assert!(error.contains("needs a dictionary larger than"), "{error}");
    let below = with_lzma_dictionary(DICTIONARY_MEMORY_KIB / 2);
    assert_eq!(read(&below, None), Ok(pattern(40_000, 0)));
}

#[test]
fn damaged_headers_and_data_are_errors() {
    let mut bytes = LZMA2_ARCHIVE.to_vec();
    bytes[8] ^= 1;
    assert!(refusal(&bytes, None).contains("damaged signature header"));
    let mut bytes = LZMA2_ARCHIVE.to_vec();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    assert!(refusal(&bytes, None).contains("damaged header"));
    let mut bytes = LZMA_ARCHIVE.to_vec();
    bytes[40] ^= 0x55;
    assert!(read(&bytes, None).is_err());
}

#[test]
fn every_truncation_and_every_flipped_byte_is_an_error_or_a_read() {
    for archive in [LZMA2_ARCHIVE, SOLID_ARCHIVE] {
        for cut in 0..archive.len() {
            assert!(read(&archive[..cut], None).is_err(), "cut at {cut}");
        }
        for at in 0..archive.len() {
            let mut bytes = archive.to_vec();
            bytes[at] ^= 0xFF;
            let _ = read(&bytes, Some("second.img"));
            let _ = read(&bytes, None);
        }
    }
}
