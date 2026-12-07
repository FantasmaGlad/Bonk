use std::io::Write;

use super::*;
use crate::read_at::ReadAt;

const BITS: u32 = 9;
const CLUSTER: usize = 1 << BITS;
const L1_AT: usize = CLUSTER;
const L2_AT: usize = 2 * CLUSTER;

struct Bytes(Vec<u8>);

impl ReadAt for Bytes {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.0.read_exact_at(offset, buf)
    }
}

#[derive(Clone, Copy)]
enum Kept {
    Plain,
    Deflate,
    Zstd,
}

fn packed(cluster: &[u8], kept: Kept) -> Vec<u8> {
    match kept {
        Kept::Plain => cluster.to_vec(),
        Kept::Deflate => {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            let _ = encoder.write_all(cluster);
            encoder.finish().unwrap_or_default()
        }
        Kept::Zstd => {
            ruzstd::encoding::compress_to_vec(cluster, ruzstd::encoding::CompressionLevel::Fastest)
        }
    }
}

/// One first-level cluster, then the second-level tables, then the data; clusters of zeros are left out.
fn disk(image: &[u8], kept: Kept, version: u32) -> Vec<u8> {
    let clusters: Vec<&[u8]> = image.chunks(CLUSTER).collect();
    let tables = clusters.len().div_ceil(CLUSTER / 8);
    let mut out = vec![0u8; L2_AT + tables * CLUSTER];
    out[..4].copy_from_slice(b"QFI\xFB");
    out[4..8].copy_from_slice(&version.to_be_bytes());
    out[20..24].copy_from_slice(&BITS.to_be_bytes());
    out[24..32].copy_from_slice(&(image.len() as u64).to_be_bytes());
    out[36..40].copy_from_slice(&(tables as u32).to_be_bytes());
    out[40..48].copy_from_slice(&(L1_AT as u64).to_be_bytes());
    if matches!(kept, Kept::Zstd) {
        out[72..80].copy_from_slice(&COMPRESSION_TYPE.to_be_bytes());
        out[104] = 1;
    }
    for table in 0..tables {
        let at = (L2_AT + table * CLUSTER) as u64;
        out[L1_AT + table * 8..][..8].copy_from_slice(&at.to_be_bytes());
    }
    for (index, cluster) in clusters.iter().enumerate() {
        if cluster.iter().all(|byte| *byte == 0) {
            continue;
        }
        let start = out.len() as u64;
        let mut whole = cluster.to_vec();
        whole.resize(CLUSTER, 0);
        let data = packed(&whole, kept);
        let entry = if matches!(kept, Kept::Plain) {
            start
        } else {
            assert!(
                data.len() <= CLUSTER,
                "a packed cluster never outgrows its cluster"
            );
            let last = start + data.len() as u64 - 1;
            COMPRESSED | (last / 512 - start / 512) << (62 - (BITS - 8)) | start
        };
        out.extend(data);
        out[L2_AT + index * 8..][..8].copy_from_slice(&entry.to_be_bytes());
    }
    out
}

fn image() -> Vec<u8> {
    let mut image: Vec<u8> = (0..150 * CLUSTER + 300)
        .map(|i| (i / 97 % 251) as u8 | 1)
        .collect();
    image[CLUSTER..3 * CLUSTER].fill(0);
    image[60 * CLUSTER..70 * CLUSTER].fill(0);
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
    assert_eq!(opened.format, Format::Qcow2);
    Ok(out)
}

fn refusal(bytes: Vec<u8>) -> String {
    read(bytes).err().unwrap_or_default()
}

fn patched(at: usize, value: &[u8]) -> Vec<u8> {
    let mut bytes = disk(&image(), Kept::Plain, 3);
    bytes[at..at + value.len()].copy_from_slice(value);
    bytes
}

#[test]
fn disk_read_whatever_its_version_and_packing() {
    let image = image();
    let cases = [
        (Kept::Plain, 2),
        (Kept::Plain, 3),
        (Kept::Deflate, 2),
        (Kept::Deflate, 3),
        (Kept::Zstd, 3),
    ];
    for (index, (kept, version)) in cases.into_iter().enumerate() {
        let bytes = disk(&image, kept, version);
        assert_eq!(read(bytes).as_deref(), Ok(&image[..]), "case {index}");
    }
}

#[test]
fn cluster_flagged_zero_reads_as_zeros_whatever_it_holds() {
    let image = image();
    let mut bytes = disk(&image, Kept::Plain, 3);
    bytes[L2_AT + 7] |= 1;
    let mut expected = image.clone();
    expected[..CLUSTER].fill(0);
    assert_eq!(read(bytes), Ok(expected));
}

#[test]
fn unreadable_disks_are_refused_with_their_reason() {
    let cases = [
        (
            patched(8, &4096u64.to_be_bytes()),
            "only the changes to another disk",
        ),
        (patched(32, &2u32.to_be_bytes()), "is encrypted"),
        (patched(72, &CORRUPT.to_be_bytes()), "is marked corrupt"),
        (
            patched(72, &EXTERNAL_DATA.to_be_bytes()),
            "data in another file",
        ),
        (patched(72, &EXTENDED_L2.to_be_bytes()), "uses subclusters"),
        (
            patched(72, &(1u64 << 40).to_be_bytes()),
            "a feature Bonk does not know",
        ),
        (
            patched(72, &COMPRESSION_TYPE.to_be_bytes()),
            "a method Bonk does not read",
        ),
        (patched(4, &4u32.to_be_bytes()), "no version 2 or 3 header"),
        (patched(0, b"QFI\0"), "no version 2 or 3 header"),
        (
            patched(20, &8u32.to_be_bytes()),
            "cluster size out of bounds",
        ),
        (
            patched(20, &22u32.to_be_bytes()),
            "cluster size out of bounds",
        ),
        (
            patched(36, &1u32.to_be_bytes()),
            "first-level table out of bounds",
        ),
        (
            patched(40, &u64::MAX.to_be_bytes()),
            "first-level table out of bounds",
        ),
        (
            patched(24, &u64::MAX.to_be_bytes()),
            "first-level table out of bounds",
        ),
        (vec![0u8; 10], "image unreadable"),
    ];
    for (bytes, expected) in cases {
        let error = refusal(bytes);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn tables_pointing_outside_the_file_are_errors() {
    let far = (1u64 << 40).to_be_bytes();
    let packed_far = (COMPRESSED | 1 << 40).to_be_bytes();
    let cases = [
        (patched(L1_AT, &far), "second-level table beyond the end"),
        (patched(L2_AT, &far), "cluster beyond the end"),
        (
            patched(L2_AT, &packed_far),
            "compressed cluster beyond the end",
        ),
        (
            patched(L2_AT, &(COMPRESSED | 3).to_be_bytes()),
            "compressed cluster:",
        ),
    ];
    for (bytes, expected) in cases {
        let error = refusal(bytes);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn no_flipped_header_or_table_byte_panics() {
    for kept in [Kept::Plain, Kept::Deflate, Kept::Zstd] {
        let whole = disk(&image(), kept, 3);
        for at in (0..112).chain(L1_AT..L1_AT + 24).chain(L2_AT..L2_AT + 64) {
            let mut bytes = whole.clone();
            bytes[at] ^= 0xFF;
            let _ = read(bytes);
        }
    }
}
