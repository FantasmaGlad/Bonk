// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::Cursor;

use super::testing::{gzip, xz_checked, xz_stored, xz_stored_with_dictionary};
use super::*;

fn sample(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 % 251) as u8).collect()
}

fn read_all(source: &mut Source) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    source.reader.read_to_end(&mut out)?;
    Ok(out)
}

#[test]
fn formats_recognized_by_their_first_bytes() {
    assert_eq!(
        Format::detect(&[0xFD, b'7', b'z', b'X', b'Z', 0, 1]),
        Format::Xz
    );
    assert_eq!(Format::detect(&[0x28, 0xB5, 0x2F, 0xFD, 0]), Format::Zstd);
    assert_eq!(Format::detect(&[0x1F, 0x8B, 8]), Format::Gzip);
    assert_eq!(Format::detect(b"BZh91AY"), Format::Bzip2);
    assert_eq!(Format::detect(b"PK\x03\x04"), Format::Zip);
    assert_eq!(
        Format::detect(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C, 0]),
        Format::SevenZip
    );
    assert_eq!(Format::detect(b"\xEB\x63\x90MSDOS"), Format::Raw);
    assert_eq!(Format::detect(&[]), Format::Raw);
    assert_eq!(Format::detect(&[0x1F]), Format::Raw);
}

#[test]
fn raw_image_read_as_is_with_its_size() -> Result<(), Box<dyn std::error::Error>> {
    let data = sample(10_000);
    let mut source = open(Cursor::new(data.clone()), Some(data.len() as u64))?;
    assert_eq!(source.format, Format::Raw);
    assert_eq!(source.output_len, Some(10_000));
    assert_eq!(read_all(&mut source)?, data);
    Ok(())
}

#[test]
fn gzip_streams_and_counts_the_input() -> Result<(), Box<dyn std::error::Error>> {
    let data = sample(300_000);
    let packed = gzip(&data);
    let packed_len = packed.len() as u64;
    let mut source = open(Cursor::new(packed), Some(packed_len))?;
    assert_eq!(source.format, Format::Gzip);
    assert_eq!(source.output_len, None);
    assert_eq!(read_all(&mut source)?, data);
    Ok(())
}

#[test]
fn concatenated_gzip_is_read_whole() -> Result<(), Box<dyn std::error::Error>> {
    let (a, b) = (sample(1000), sample(2000));
    let mut packed = gzip(&a);
    packed.extend(gzip(&b));
    let mut source = open(Cursor::new(packed), None)?;
    let mut expected = a;
    expected.extend(b);
    assert_eq!(read_all(&mut source)?, expected);
    Ok(())
}

#[test]
fn xz_streams() -> Result<(), Box<dyn std::error::Error>> {
    let data = sample(200_000);
    let mut source = open(Cursor::new(xz_stored(&data)), None)?;
    assert_eq!(source.format, Format::Xz);
    assert_eq!(read_all(&mut source)?, data);
    Ok(())
}

#[test]
fn xz_with_a_huge_dictionary_is_refused_without_allocation()
-> Result<(), Box<dyn std::error::Error>> {
    let data = sample(1000);
    let mut source = open(Cursor::new(xz_stored_with_dictionary(&data, 30)), None)?;
    assert_eq!(read_all(&mut source)?, data);
    let mut source = open(Cursor::new(xz_stored_with_dictionary(&data, 40)), None)?;
    assert!(read_all(&mut source).is_err());
    Ok(())
}

#[test]
fn truncated_xz_gives_an_error() -> Result<(), Box<dyn std::error::Error>> {
    let data = sample(200_000);
    let mut packed = xz_stored(&data);
    packed.truncate(packed.len() - 40);
    let mut source = open(Cursor::new(packed), None)?;
    let mut out = Vec::new();
    assert!(source.reader.read_to_end(&mut out).is_err());
    assert!(data.starts_with(&out));
    Ok(())
}

#[test]
fn concatenated_xz_is_read_whole() -> Result<(), Box<dyn std::error::Error>> {
    let (a, b) = (sample(1000), sample(2000));
    let mut packed = xz_stored(&a);
    packed.extend([0; 4]);
    packed.extend(xz_stored(&b));
    let mut source = open(Cursor::new(packed), None)?;
    let mut expected = a;
    expected.extend(b);
    assert_eq!(read_all(&mut source)?, expected);
    Ok(())
}

const XZ_FOOTER: usize = 12;
const XZ_INDEX: usize = 12;

#[test]
fn xz_with_a_wrong_checksum_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
    let data = sample(1000);
    let packed = xz_checked(&data);
    assert_eq!(
        read_all(&mut open(Cursor::new(packed.clone()), None)?)?,
        data
    );
    let index = packed.len() - XZ_FOOTER - XZ_INDEX;
    let footer = packed.len() - XZ_FOOTER;
    for (what, at) in [
        ("content", index - 100),
        ("block checksum", index - 1),
        ("index", index + 2),
        ("index checksum", footer - 1),
        ("footer checksum", footer),
        ("footer", footer + 4),
        ("closing magic", packed.len() - 1),
    ] {
        let mut wrong = packed.clone();
        wrong[at] ^= 1;
        let read = read_all(&mut open(Cursor::new(wrong), None)?);
        assert!(read.is_err(), "{what}");
    }
    Ok(())
}

#[test]
fn xz_partial_read_then_drop() -> Result<(), Box<dyn std::error::Error>> {
    let data = sample(3_000_000);
    let mut source = open(Cursor::new(xz_stored(&data)), None)?;
    let mut first = [0u8; 100];
    source.reader.read_exact(&mut first)?;
    assert_eq!(&first[..], &data[..100]);
    drop(source);
    Ok(())
}

#[test]
fn corrupt_gzip_is_a_read_error() -> Result<(), Box<dyn std::error::Error>> {
    let mut packed = gzip(&sample(50_000));
    let middle = packed.len() / 2;
    packed[middle] ^= 0xFF;
    packed.truncate(packed.len() - 8);
    let mut source = open(Cursor::new(packed), None)?;
    assert!(read_all(&mut source).is_err());
    Ok(())
}

#[test]
fn a_zip_stream_is_refused_with_a_useful_message() {
    let error = open(Cursor::new(b"PK\x03\x04rest".to_vec()), None).err();
    assert!(matches!(error, Some(CodecError::Unsupported(Format::Zip))));
    assert!(error.is_some_and(|e| e.to_string().contains("decompress the image")));
}

#[test]
fn a_7z_archive_is_left_to_its_positional_reader() {
    let archive = include_bytes!("sevenzip/fixtures/lzma2.7z");
    let error = open(Cursor::new(archive.to_vec()), None).err();
    assert!(matches!(
        error,
        Some(CodecError::Unsupported(Format::SevenZip))
    ));
}

#[test]
fn bzip2_is_decoded_by_open() -> Result<(), Box<dyn std::error::Error>> {
    let packed = include_bytes!("bzip2/fixtures/sample.bz2");
    let mut source = open(Cursor::new(packed.to_vec()), Some(packed.len() as u64))?;
    assert_eq!((source.format, source.output_len), (Format::Bzip2, None));
    assert_eq!(read_all(&mut source)?, sample(50_000));
    Ok(())
}

#[test]
fn a_damaged_bzip2_stream_is_a_read_error() -> Result<(), Box<dyn std::error::Error>> {
    let mut source = open(Cursor::new(b"BZh91AY&SYxxxxxxxxxxxxxxxx".to_vec()), None)?;
    assert!(read_all(&mut source).is_err());
    Ok(())
}

fn zstd(data: &[u8]) -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(data, ruzstd::encoding::CompressionLevel::Fastest)
}

#[test]
fn multi_frame_zstd_is_read_whole() -> Result<(), Box<dyn std::error::Error>> {
    let (a, b) = (sample(100_000), sample(70_000));
    let mut packed = zstd(&a);
    packed.extend(zstd(&b));
    let mut source = open(Cursor::new(packed), None)?;
    let mut expected = a;
    expected.extend(b);
    assert_eq!(read_all(&mut source)?, expected);
    Ok(())
}

#[test]
fn zstd_skips_a_skippable_frame() -> Result<(), Box<dyn std::error::Error>> {
    let (a, b) = (sample(1000), sample(2000));
    let mut packed = zstd(&a);
    packed.extend(0x184D_2A50u32.to_le_bytes());
    packed.extend(5u32.to_le_bytes());
    packed.extend(b"xxxxx");
    packed.extend(zstd(&b));
    let mut source = open(Cursor::new(packed), None)?;
    let mut expected = a;
    expected.extend(b);
    assert_eq!(read_all(&mut source)?, expected);
    Ok(())
}

#[test]
fn zstd_followed_by_data_is_an_error_like_gzip_and_xz() -> Result<(), Box<dyn std::error::Error>> {
    let mut packed = zstd(&sample(1000));
    packed.extend(b"GARBAGE-GARBAGE");
    let mut source = open(Cursor::new(packed), None)?;
    assert!(read_all(&mut source).is_err());
    Ok(())
}

#[test]
fn zstd_with_a_wrong_checksum_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
    let data = b"bonk";
    let mut packed = vec![0x28, 0xB5, 0x2F, 0xFD, 0x24, data.len() as u8];
    packed.extend([(data.len() as u8) << 3 | 1, 0, 0]);
    packed.extend(data);
    packed.extend([0, 0, 0, 0]);
    let mut source = open(Cursor::new(packed), None)?;
    assert!(read_all(&mut source).is_err());
    Ok(())
}

#[test]
fn truncated_zstd_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
    let mut packed = zstd(&sample(300_000));
    packed.truncate(packed.len() * 3 / 4);
    let mut source = open(Cursor::new(packed), None)?;
    assert!(read_all(&mut source).is_err());
    Ok(())
}

#[test]
fn zstd_invalid_signature_after_the_magic_is_an_error() {
    let error = open(
        Cursor::new(vec![0x28, 0xB5, 0x2F, 0xFD, 0xFF, 0xFF, 0xFF]),
        None,
    )
    .err();
    assert!(matches!(error, Some(CodecError::Io(_))));
}

#[test]
fn vmdk_text_descriptor_is_refused_as_such() {
    let text = b"# Disk DescriptorFile\nversion=1\nRW 8 FLAT \"disk-flat.vmdk\" 0\n";
    let error = open(Cursor::new(text.to_vec()), None).err();
    assert!(error.is_some_and(|e| e.to_string().contains("vmdk descriptor")));
}
