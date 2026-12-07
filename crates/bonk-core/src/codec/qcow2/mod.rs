use std::io::{self, Read};
use std::sync::Arc;

use super::window::{Positional, Window};
use super::{CodecError, Format, Source};

pub(super) const MAGIC: &[u8; 4] = b"QFI\xFB";
const HEADER_V2: usize = 72;
const HEADER_V3: usize = 104;
const SECTOR: u64 = 512;
const MIN_CLUSTER_BITS: u32 = 9;
/// QEMU opens no image with larger clusters.
const MAX_CLUSTER_BITS: u32 = 21;
/// QEMU's own limit on the first-level table, 32 MiB of entries.
const MAX_L1_ENTRIES: u64 = (32 << 20) / 8;
const DIRTY: u64 = 1;
const CORRUPT: u64 = 1 << 1;
const EXTERNAL_DATA: u64 = 1 << 2;
const COMPRESSION_TYPE: u64 = 1 << 3;
const EXTENDED_L2: u64 = 1 << 4;
const READABLE: u64 = DIRTY | COMPRESSION_TYPE;
const OFFSET: u64 = 0x00FF_FFFF_FFFF_FE00;
const COMPRESSED: u64 = 1 << 62;
const ZERO: u64 = 1;

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("qcow2: {what}"))
}

fn refused(why: &str) -> CodecError {
    CodecError::Archive(format!(
        "qcow2 disk {why}: convert it to a plain qcow2 or raw image first"
    ))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from(u32_at(bytes, at)) << 32 | u64::from(u32_at(bytes, at + 4))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Packing {
    Deflate,
    Zstd,
}

struct Header {
    cluster_bits: u32,
    size: u64,
    l1_offset: u64,
    l1_entries: u64,
    packing: Packing,
}

fn header(source: &Positional) -> Result<Header, CodecError> {
    let mut fixed = [0u8; HEADER_V3 + 1];
    source.read_exact_at(0, &mut fixed[..HEADER_V2])?;
    let version = u32_at(&fixed, 4);
    if &fixed[..4] != MAGIC || !(2..=3).contains(&version) {
        return Err(invalid("no version 2 or 3 header").into());
    }
    let mut features = 0;
    let mut packing = Packing::Deflate;
    if version == 3 {
        source.read_exact_at(0, &mut fixed[..HEADER_V3])?;
        features = u64_at(&fixed, 72);
        if features & COMPRESSION_TYPE != 0 {
            source.read_exact_at(0, &mut fixed)?;
            packing = match fixed[HEADER_V3] {
                1 => Packing::Zstd,
                _ => return Err(refused("packed by a method Bonk does not read")),
            };
        }
    }
    if u64_at(&fixed, 8) != 0 {
        return Err(refused("holds only the changes to another disk"));
    }
    if u32_at(&fixed, 32) != 0 {
        return Err(refused("is encrypted"));
    }
    match features & !READABLE {
        0 => {}
        CORRUPT => return Err(refused("is marked corrupt")),
        EXTERNAL_DATA => return Err(refused("keeps its data in another file")),
        EXTENDED_L2 => return Err(refused("uses subclusters")),
        _ => return Err(refused("uses a feature Bonk does not know")),
    }
    Ok(Header {
        cluster_bits: u32_at(&fixed, 20),
        size: u64_at(&fixed, 24),
        l1_entries: u64::from(u32_at(&fixed, 36)),
        l1_offset: u64_at(&fixed, 40),
        packing,
    })
}

/// The disk of a qcow2 file as a stream of its clusters, unallocated ones as zeros.
///
/// # Errors
/// No qcow2 header, a disk Bonk does not read (encrypted, backed by another, external data, subclusters), or
/// tables that point outside the file.
pub fn source(source: Positional, len: u64) -> Result<Source, CodecError> {
    let header = header(&source)?;
    if !(MIN_CLUSTER_BITS..=MAX_CLUSTER_BITS).contains(&header.cluster_bits) {
        return Err(invalid("cluster size out of bounds").into());
    }
    let cluster = 1u64 << header.cluster_bits;
    let needed = header.size.div_ceil(cluster).div_ceil(cluster / 8);
    let fits = header
        .l1_offset
        .checked_add(needed * 8)
        .is_some_and(|end| end <= len);
    if needed > header.l1_entries || needed > MAX_L1_ENTRIES || !fits {
        return Err(invalid("first-level table out of bounds").into());
    }
    let mut bytes = vec![0u8; usize::try_from(needed * 8).map_err(|_| invalid("table too large"))?];
    source.read_exact_at(header.l1_offset, &mut bytes)?;
    Ok(Source {
        reader: Box::new(Clusters {
            source,
            len,
            l1: table(&bytes),
            cluster_bits: header.cluster_bits,
            size: header.size,
            packing: header.packing,
            position: 0,
            l2: None,
            unpacked: None,
        }),
        format: Format::Qcow2,
        output_len: Some(header.size),
    })
}

fn table(bytes: &[u8]) -> Vec<u64> {
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|entry| u64::from_be_bytes(*entry))
        .collect()
}

struct Clusters {
    source: Positional,
    len: u64,
    l1: Vec<u64>,
    cluster_bits: u32,
    size: u64,
    packing: Packing,
    position: u64,
    /// The second-level table last read, with its index in the first.
    l2: Option<(usize, Vec<u64>)>,
    /// The compressed cluster last inflated, with its index on the disk.
    unpacked: Option<(u64, Vec<u8>)>,
}

impl Clusters {
    fn cluster(&self) -> u64 {
        1 << self.cluster_bits
    }

    fn cluster_len(&self) -> io::Result<usize> {
        usize::try_from(self.cluster()).map_err(|_| invalid("cluster too large"))
    }

    /// Zero for a cluster no table maps.
    fn entry(&mut self, index: u64) -> io::Result<u64> {
        let per_table = self.cluster() / 8;
        let l1_index =
            usize::try_from(index / per_table).map_err(|_| invalid("offset too large"))?;
        let within = usize::try_from(index % per_table).map_err(|_| invalid("offset too large"))?;
        let at = self.l1.get(l1_index).copied().unwrap_or(0) & OFFSET;
        if at == 0 {
            return Ok(0);
        }
        if self.l2.as_ref().is_none_or(|(held, _)| *held != l1_index) {
            let mut bytes = vec![0u8; self.cluster_len()?];
            if at
                .checked_add(self.cluster())
                .is_none_or(|end| end > self.len)
            {
                return Err(invalid("second-level table beyond the end of the file"));
            }
            self.source.read_exact_at(at, &mut bytes)?;
            self.l2 = Some((l1_index, table(&bytes)));
        }
        Ok(self.l2.as_ref().map_or(0, |(_, entries)| entries[within]))
    }

    fn unpack(&mut self, index: u64, entry: u64) -> io::Result<()> {
        if self
            .unpacked
            .as_ref()
            .is_some_and(|(held, _)| *held == index)
        {
            return Ok(());
        }
        let offset_bits = 62 - (self.cluster_bits - 8);
        let start = entry & ((1 << offset_bits) - 1);
        let sectors = (entry & (COMPRESSED - 1)) >> offset_bits;
        // The file may end inside the last sector the entry counts.
        let end = ((start / SECTOR + 1 + sectors) * SECTOR).min(self.len);
        if start >= end {
            return Err(invalid("compressed cluster beyond the end of the file"));
        }
        let packed = Window::new(Arc::clone(&self.source), start, end);
        let mut plain = vec![0u8; self.cluster_len()?];
        match self.packing {
            Packing::Deflate => flate2::read::DeflateDecoder::new(packed).read_exact(&mut plain),
            Packing::Zstd => ruzstd::decoding::StreamingDecoder::new(packed)
                .map_err(|e| invalid(&e.to_string()))?
                .read_exact(&mut plain),
        }
        .map_err(|e| invalid(&format!("compressed cluster: {e}")))?;
        self.unpacked = Some((index, plain));
        Ok(())
    }
}

impl Read for Clusters {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let cluster = self.cluster();
        let within = self.position % cluster;
        let left = (cluster - within).min(self.size - self.position);
        let n = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        if n == 0 {
            return Ok(0);
        }
        let index = self.position / cluster;
        let entry = self.entry(index)?;
        let at = entry & OFFSET;
        if entry & COMPRESSED != 0 {
            self.unpack(index, entry)?;
            let start = usize::try_from(within).map_err(|_| invalid("cluster too large"))?;
            if let Some((_, plain)) = &self.unpacked {
                buf[..n].copy_from_slice(&plain[start..start + n]);
            }
        } else if entry & ZERO != 0 || at == 0 {
            buf[..n].fill(0);
        } else {
            if at + within + n as u64 > self.len {
                return Err(invalid("cluster beyond the end of the file"));
            }
            self.source.read_exact_at(at + within, &mut buf[..n])?;
        }
        self.position += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests;
