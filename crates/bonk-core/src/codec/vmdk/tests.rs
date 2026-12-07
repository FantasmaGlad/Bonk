use std::io::Write;

use super::*;
use crate::read_at::ReadAt;

const GRAIN: usize = 8 * 512;
const PER_TABLE: usize = 16;
const DESCRIPTOR: &str = "# Disk DescriptorFile\nversion=1\nCID=1\nparentCID=ffffffff\n\
    createType=\"monolithicSparse\"\nRW 1 SPARSE \"disk.vmdk\"\n";

struct Bytes(Vec<u8>);

impl ReadAt for Bytes {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.0.read_exact_at(offset, buf)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Sparse,
    /// Compressed grains behind markers, tables after the grains, directory given by the footer.
    Stream,
}

fn header(image_len: usize, layout: Layout, directory: u64) -> Vec<u8> {
    let mut out = vec![0u8; 512];
    out[..4].copy_from_slice(b"KDMV");
    let stream = layout == Layout::Stream;
    out[4..8].copy_from_slice(&if stream { 3u32 } else { 1 }.to_le_bytes());
    out[8..12].copy_from_slice(&if stream { 0x3_0001u32 } else { 1 }.to_le_bytes());
    out[12..20].copy_from_slice(&((image_len / 512) as u64).to_le_bytes());
    out[20..28].copy_from_slice(&((GRAIN / 512) as u64).to_le_bytes());
    out[28..36].copy_from_slice(&1u64.to_le_bytes());
    out[36..44].copy_from_slice(&1u64.to_le_bytes());
    out[44..48].copy_from_slice(&(PER_TABLE as u32).to_le_bytes());
    out[56..64].copy_from_slice(&directory.to_le_bytes());
    out[77] = u8::from(stream);
    out
}

fn sector(out: &[u8]) -> u32 {
    (out.len() / 512) as u32
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(512), 0);
}

/// Grains of zeros are left out of the file.
fn disk(image: &[u8], layout: Layout, descriptor: &str) -> Vec<u8> {
    let mut out = vec![0u8; 1024];
    out[512..512 + descriptor.len()].copy_from_slice(descriptor.as_bytes());
    let mut grains = Vec::new();
    for (index, grain) in image.chunks(GRAIN).enumerate() {
        if grain.iter().all(|byte| *byte == 0) {
            grains.push(0u32);
            continue;
        }
        grains.push(sector(&out));
        if layout == Layout::Stream {
            let mut encoder =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            let _ = encoder.write_all(grain);
            let packed = encoder.finish().unwrap_or_default();
            out.extend(((index * GRAIN / 512) as u64).to_le_bytes());
            out.extend((packed.len() as u32).to_le_bytes());
            out.extend(packed);
        } else {
            out.extend(grain);
        }
        pad(&mut out);
    }
    let mut directory = Vec::new();
    for table in grains.chunks(PER_TABLE) {
        directory.push(sector(&out));
        table
            .iter()
            .for_each(|entry| out.extend(entry.to_le_bytes()));
        out.resize(out.len() + (PER_TABLE - table.len()) * 4, 0);
        pad(&mut out);
    }
    let at = u64::from(sector(&out));
    directory
        .iter()
        .for_each(|entry| out.extend(entry.to_le_bytes()));
    pad(&mut out);
    if layout == Layout::Stream {
        out.extend(header(image.len(), layout, at));
        out.extend([0u8; 512]);
        out[..512].copy_from_slice(&header(image.len(), layout, u64::MAX));
    } else {
        out[..512].copy_from_slice(&header(image.len(), layout, at));
    }
    out
}

fn image() -> Vec<u8> {
    let mut image: Vec<u8> = (0..40 * GRAIN + 1024)
        .map(|i| (i / 97 % 251) as u8 | 1)
        .collect();
    image[GRAIN..3 * GRAIN].fill(0);
    image[16 * GRAIN..33 * GRAIN].fill(0);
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
    assert_eq!(opened.format, Format::Vmdk);
    Ok(out)
}

fn refusal(bytes: Vec<u8>) -> String {
    read(bytes).err().unwrap_or_default()
}

fn patched(layout: Layout, at: usize, value: &[u8]) -> Vec<u8> {
    let mut bytes = disk(&image(), layout, DESCRIPTOR);
    bytes[at..at + value.len()].copy_from_slice(value);
    bytes
}

#[test]
fn sparse_and_stream_optimized_disks_give_the_image() {
    let image = image();
    for layout in [Layout::Sparse, Layout::Stream] {
        let bytes = disk(&image, layout, DESCRIPTOR);
        assert!(bytes.len() < image.len());
        assert_eq!(read(bytes).as_deref(), Ok(&image[..]));
    }
}

#[test]
fn grain_flagged_zero_reads_as_zeros_only_when_the_header_allows_it() {
    let image = image();
    let whole = disk(&image, Layout::Sparse, DESCRIPTOR);
    let table = (u32_at(&whole, u64_at(&whole, 56) as usize * 512) * 512) as usize;
    let mut flagged = whole.clone();
    flagged[8] |= 4;
    flagged[table..table + 4].copy_from_slice(&1u32.to_le_bytes());
    let mut expected = image.clone();
    expected[..GRAIN].fill(0);
    assert_eq!(read(flagged), Ok(expected));
}

#[test]
fn unreadable_disks_are_refused_with_their_reason() {
    let image = image();
    let child = DESCRIPTOR.replace("parentCID=ffffffff", "parentCID=1a2b3c4d");
    let split = format!("{DESCRIPTOR}RW 1 SPARSE \"disk-s002.vmdk\"\n");
    let cases = [
        (
            disk(&image, Layout::Sparse, &child),
            "only the changes to another disk",
        ),
        (
            disk(&image, Layout::Sparse, &split),
            "split over several files",
        ),
        (
            patched(Layout::Sparse, 36, &0u64.to_le_bytes()),
            "one piece of a disk",
        ),
        (
            patched(Layout::Stream, 77, &[2]),
            "a method Bonk does not read",
        ),
        (
            patched(Layout::Sparse, 4, &4u32.to_le_bytes()),
            "no version 1 to 3 header",
        ),
        (
            patched(Layout::Sparse, 20, &24u64.to_le_bytes()),
            "grain size out of bounds",
        ),
        (
            patched(Layout::Sparse, 20, &(1u64 << 40).to_le_bytes()),
            "grain size out of bounds",
        ),
        (
            patched(Layout::Sparse, 44, &0u32.to_le_bytes()),
            "grain tables out of bounds",
        ),
        (
            patched(Layout::Sparse, 12, &u64::MAX.to_le_bytes()),
            "capacity out of bounds",
        ),
        (
            patched(Layout::Sparse, 12, &(1u64 << 50).to_le_bytes()),
            "grain tables out of bounds",
        ),
        (
            patched(Layout::Sparse, 28, &u64::MAX.to_le_bytes()),
            "descriptor out of bounds",
        ),
        (
            patched(Layout::Sparse, 56, &(1u64 << 40).to_le_bytes()),
            "table beyond the end",
        ),
        (vec![0u8; 100], "image unreadable"),
    ];
    for (bytes, expected) in cases {
        let error = refusal(bytes);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn grains_pointing_outside_the_file_are_errors() {
    let image = image();
    for (layout, expected) in [
        (Layout::Sparse, "grain beyond the end"),
        (Layout::Stream, "compressed grain out of place"),
    ] {
        let whole = disk(&image, layout, DESCRIPTOR);
        let footer = if layout == Layout::Stream {
            whole.len() - 1024
        } else {
            0
        };
        let directory = u64_at(&whole, footer + 56) as usize * 512;
        let table = (u32_at(&whole, directory) * 512) as usize;
        let mut bytes = whole.clone();
        bytes[table..table + 4].copy_from_slice(&0x00FF_FFFFu32.to_le_bytes());
        let error = refusal(bytes);
        assert!(error.contains(expected), "{error}");
    }
    let mut misplaced = disk(&image, Layout::Stream, DESCRIPTOR);
    misplaced[1024] ^= 1;
    assert!(refusal(misplaced).contains("compressed grain out of place"));
}

#[test]
fn compressed_grain_of_the_wrong_size_is_an_error() {
    let image = image();
    for plain in [
        &image[..GRAIN / 2],
        &[&image[..GRAIN], &[1u8][..]].concat()[..],
    ] {
        let mut bytes = disk(&image, Layout::Stream, DESCRIPTOR);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        let _ = encoder.write_all(plain);
        let packed = encoder.finish().unwrap_or_default();
        bytes[1032..1036].copy_from_slice(&(packed.len() as u32).to_le_bytes());
        bytes[1036..1036 + packed.len()].copy_from_slice(&packed);
        let error = refusal(bytes);
        assert!(error.contains("wrong size"), "{error}");
    }
}

#[test]
fn no_flipped_header_or_table_byte_panics() {
    for layout in [Layout::Sparse, Layout::Stream] {
        let whole = disk(&image(), layout, DESCRIPTOR);
        let tables = whole.len() - 4096;
        for at in (0..80).chain(1024..1040).chain(tables..whole.len()) {
            let mut bytes = whole.clone();
            bytes[at] ^= 0xFF;
            let _ = read(bytes);
        }
    }
}
