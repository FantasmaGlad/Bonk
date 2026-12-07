use std::io::{Read, Write};
use std::sync::Arc;

use super::*;
use crate::read_at::ReadAt;

const WIDE: u32 = u32::MAX;

type Expected<'a> = Result<&'a [u8], &'a str>;

struct Packed<'a> {
    name: &'a str,
    data: &'a [u8],
    method: u16,
    flags: u16,
}

fn stored<'a>(name: &'a str, data: &'a [u8]) -> Packed<'a> {
    Packed {
        name,
        data,
        method: 0,
        flags: 0,
    }
}

fn deflated<'a>(name: &'a str, data: &'a [u8]) -> Packed<'a> {
    Packed {
        method: 8,
        ..stored(name, data)
    }
}

fn body(file: &Packed<'_>) -> Vec<u8> {
    if file.method != 8 {
        return file.data.to_vec();
    }
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    let _ = encoder.write_all(file.data);
    encoder.finish().unwrap_or_default()
}

fn extra(values: &[u64]) -> Vec<u8> {
    let mut out = 1u16.to_le_bytes().to_vec();
    out.extend(((values.len() * 8) as u16).to_le_bytes());
    values
        .iter()
        .for_each(|value| out.extend(value.to_le_bytes()));
    out
}

fn header(
    signature: u32,
    made_by: bool,
    file: &Packed<'_>,
    sizes: [u32; 2],
    extra: usize,
) -> Vec<u8> {
    let mut out = signature.to_le_bytes().to_vec();
    if made_by {
        out.extend(45u16.to_le_bytes());
    }
    for field in [45, file.flags, file.method, 0, 0] {
        out.extend(field.to_le_bytes());
    }
    out.extend(crate::partition::crc32(file.data).to_le_bytes());
    out.extend(sizes[0].to_le_bytes());
    out.extend(sizes[1].to_le_bytes());
    out.extend((file.name.len() as u16).to_le_bytes());
    out.extend((extra as u16).to_le_bytes());
    out
}

/// With `zip64`, every size and offset is given by the zip64 fields, as for an archive over 4 GiB.
fn archive(files: &[Packed<'_>], zip64: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for file in files {
        let (offset, packed) = (out.len() as u64, body(file));
        let lengths = [file.data.len() as u64, packed.len() as u64];
        let sizes = if zip64 {
            [WIDE, WIDE]
        } else {
            [packed.len() as u32, file.data.len() as u32]
        };
        let local = if zip64 { extra(&lengths) } else { Vec::new() };
        out.extend(header(0x0403_4B50, false, file, sizes, local.len()));
        out.extend(file.name.as_bytes());
        out.extend(&local);
        out.extend(&packed);
        let wide = if zip64 {
            extra(&[lengths[0], lengths[1], offset])
        } else {
            Vec::new()
        };
        central.extend(header(0x0201_4B50, true, file, sizes, wide.len()));
        central.extend([0u8; 10]);
        central.extend(if zip64 { WIDE } else { offset as u32 }.to_le_bytes());
        central.extend(file.name.as_bytes());
        central.extend(&wide);
    }
    let (start, count) = (out.len() as u64, files.len() as u64);
    out.extend(&central);
    if zip64 {
        let record = out.len() as u64;
        out.extend(0x0606_4B50u32.to_le_bytes());
        out.extend(44u64.to_le_bytes());
        out.extend([45, 0, 45, 0]);
        out.extend([0u8; 8]);
        for value in [count, count, central.len() as u64, start] {
            out.extend(value.to_le_bytes());
        }
        out.extend(0x0706_4B50u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(record.to_le_bytes());
        out.extend(1u32.to_le_bytes());
    }
    out.extend(0x0605_4B50u32.to_le_bytes());
    out.extend([0u8; 4]);
    let narrow = if zip64 { u16::MAX } else { count as u16 };
    out.extend(narrow.to_le_bytes());
    out.extend(narrow.to_le_bytes());
    out.extend(if zip64 { WIDE } else { central.len() as u32 }.to_le_bytes());
    out.extend(if zip64 { WIDE } else { start as u32 }.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

struct Bytes(Vec<u8>);

impl ReadAt for Bytes {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.0.read_exact_at(offset, buf)
    }
}

fn sample(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 % 251) as u8).collect()
}

fn read(bytes: Vec<u8>, wanted: Option<&str>) -> Result<Vec<u8>, String> {
    let len = bytes.len() as u64;
    let mut opened = source(Arc::new(Bytes(bytes)), len, wanted).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    opened
        .reader
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    assert_eq!(opened.output_len, Some(out.len() as u64));
    assert_eq!(opened.format, Format::Zip);
    Ok(out)
}

fn refusal(bytes: Vec<u8>) -> String {
    read(bytes, None).err().unwrap_or_default()
}

#[test]
fn image_read_whatever_its_packing_and_field_width() {
    let image = sample(200_000);
    for zip64 in [false, true] {
        for file in [stored("a.img", &image), deflated("a.img", &image)] {
            let method = file.method;
            assert_eq!(
                read(archive(&[file], zip64), None).as_deref(),
                Ok(&image[..]),
                "method {method}, zip64 {zip64}"
            );
        }
    }
}

#[test]
fn archive_comment_and_empty_image_are_read() {
    let mut bytes = archive(&[deflated("a.img", b"abc")], false);
    let end = bytes.len();
    bytes[end - 2] = 5;
    bytes.extend(b"hello");
    assert_eq!(read(bytes, None).as_deref(), Ok(&b"abc"[..]));
    assert_eq!(
        read(archive(&[stored("a.img", b"")], false), None),
        Ok(Vec::new())
    );
}

#[test]
fn image_chosen_among_the_files() {
    let files = || {
        [
            stored("os/", b""),
            stored("os/README.txt", b"read me"),
            deflated("os/disk.IMG", b"the image"),
            stored("os/sha256sum", b"sum"),
        ]
    };
    let cases: [(Option<&str>, Expected<'_>); 4] = [
        (None, Ok(b"the image")),
        (Some("os/README.txt"), Ok(b"read me")),
        (Some("disk.IMG"), Err("no file named disk.IMG")),
        (Some("os/"), Err("no file named os/")),
    ];
    for (wanted, expected) in cases {
        let got = read(archive(&files(), false), wanted);
        match expected {
            Ok(bytes) => assert_eq!(got.as_deref(), Ok(bytes), "{wanted:?}"),
            Err(text) => assert!(got.as_ref().is_err_and(|e| e.contains(text)), "{got:?}"),
        }
    }
}

#[test]
fn ambiguous_or_empty_archive_names_its_files() {
    let cases: [(Vec<Packed<'_>>, &str); 3] = [
        (
            vec![stored("a.img", b"a"), stored("b.iso", b"b")],
            "name the image among a.img, b.iso",
        ),
        (
            vec![stored("a.txt", b"a"), stored("b.txt", b"b")],
            "name the image among a.txt, b.txt",
        ),
        (vec![stored("only/", b"")], "holds no file"),
    ];
    for (files, expected) in cases {
        let error = refusal(archive(&files, false));
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn long_listing_is_cut() {
    let names: Vec<String> = (0..20).map(|i| format!("f{i}.img")).collect();
    let files: Vec<Packed<'_>> = names.iter().map(|name| stored(name, b"x")).collect();
    let error = refusal(archive(&files, false));
    assert!(error.ends_with("f11.img, ..."), "{error}");
}

#[test]
fn unreadable_images_are_refused_with_their_reason() {
    let image = sample(4096);
    let encrypted = Packed {
        flags: 1,
        ..stored("a.img", &image)
    };
    let bzip2 = Packed {
        method: 12,
        ..stored("a.img", &image)
    };
    let mut split = archive(&[stored("a.img", &image)], false);
    let end = split.len();
    split[end - 18] = 1;
    let cases = [
        (archive(&[encrypted], false), "a.img is encrypted"),
        (archive(&[bzip2], false), "a method Bonk does not read"),
        (split, "split over several files"),
    ];
    for (bytes, expected) in cases {
        let error = refusal(bytes);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn damaged_image_does_not_read_to_its_end() {
    let image = sample(100_000);
    for file in [stored("a.img", &image), deflated("a.img", &image)] {
        let method = file.method;
        let mut bytes = archive(&[file], false);
        bytes[60] ^= 0xFF;
        assert!(read(bytes, None).is_err(), "method {method}");
    }
}

#[test]
fn size_declared_by_the_directory_is_enforced() {
    let image = sample(10_000);
    let central = |bytes: &[u8]| bytes.len() - 22 - 46 - "a.img".len();
    for (delta, expected) in [(-1i32, "longer"), (1, "shorter")] {
        let mut bytes = archive(&[deflated("a.img", &image)], false);
        let at = central(&bytes) + 24;
        bytes[at..at + 4].copy_from_slice(&(10_000 + delta).to_le_bytes());
        let error = refusal(bytes);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn every_truncation_and_every_flipped_directory_byte_is_an_error_or_a_read() {
    let image = sample(3_000);
    let whole = archive(
        &[stored("notes.txt", b"n"), deflated("a.img", &image)],
        true,
    );
    for cut in 0..whole.len() {
        assert!(read(whole[..cut].to_vec(), None).is_err(), "cut at {cut}");
    }
    let directory = whole.len() - 300;
    for at in directory..whole.len() {
        let mut bytes = whole.clone();
        bytes[at] ^= 0xFF;
        let _ = read(bytes, None);
    }
}

#[test]
fn directory_sizes_are_bounded_before_allocation() {
    let mut bytes = archive(&[stored("a.img", b"abc")], false);
    let end = bytes.len() - 22;
    bytes[end + 12..end + 16].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
    let error = refusal(bytes);
    assert!(error.contains("central directory out of bounds"), "{error}");
}
