use std::io::{self, Read};
use std::sync::Arc;

use super::window::{Positional, Window};
use super::{CodecError, Format, Source};

pub(super) const MAGIC: &[u8; 4] = b"KDMV";
pub(super) const DESCRIPTOR: &[u8] = b"# Disk DescriptorFile";
const SECTOR: u64 = 512;
const HEADER_LEN: usize = 512;
/// A stream-optimized extent ends with a copy of its header, then an end-of-stream marker.
const FOOTER_FROM_END: u64 = 2 * SECTOR;
const DIRECTORY_AT_END: u64 = u64::MAX;
const ZEROED_GRAINS: u32 = 1 << 2;
const COMPRESSED: u32 = 1 << 16;
const DEFLATE: u16 = 1;
const MARKER_LEN: u64 = 12;
const ZEROED: u32 = 1;
/// VMware writes 64 KiB grains; QEMU reads none over 64 MiB.
const MAX_GRAIN_SECTORS: u64 = (64 << 20) / SECTOR;
const MAX_TABLE_ENTRIES: u64 = 1 << 20;
const MAX_DESCRIPTOR: u64 = 1 << 20;

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("vmdk: {what}"))
}

fn refused(why: &str) -> CodecError {
    CodecError::Archive(format!(
        "vmdk disk {why}: convert it to a single-file vmdk or a raw image first"
    ))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from(u32_at(bytes, at)) | u64::from(u32_at(bytes, at + 4)) << 32
}

struct Header {
    flags: u32,
    capacity: u64,
    grain: u64,
    descriptor: (u64, u64),
    per_table: u64,
    directory: u64,
    packing: u16,
}

fn header(source: &Positional, at: u64) -> Result<Header, CodecError> {
    let mut bytes = [0u8; HEADER_LEN];
    source.read_exact_at(at, &mut bytes)?;
    if &bytes[..4] != MAGIC || !(1..=3).contains(&u32_at(&bytes, 4)) {
        return Err(invalid("no version 1 to 3 header").into());
    }
    Ok(Header {
        flags: u32_at(&bytes, 8),
        capacity: u64_at(&bytes, 12),
        grain: u64_at(&bytes, 20),
        descriptor: (u64_at(&bytes, 28), u64_at(&bytes, 36)),
        per_table: u64::from(u32_at(&bytes, 44)),
        directory: u64_at(&bytes, 56),
        packing: u16::from_le_bytes([bytes[77], bytes[78]]),
    })
}

/// A lone extent is the whole disk only if its own descriptor lists it alone and names no parent.
fn check_descriptor(source: &Positional, header: &Header, len: u64) -> Result<(), CodecError> {
    let (at, sectors) = header.descriptor;
    let size = sectors.saturating_mul(SECTOR);
    if sectors == 0 {
        return Err(refused("is one piece of a disk split over several files"));
    }
    let fits = at
        .checked_mul(SECTOR)
        .and_then(|at| at.checked_add(size))
        .is_some_and(|end| end <= len);
    if size > MAX_DESCRIPTOR || !fits {
        return Err(invalid("descriptor out of bounds").into());
    }
    let mut bytes = vec![0u8; usize::try_from(size).map_err(|_| invalid("descriptor too large"))?];
    source.read_exact_at(at * SECTOR, &mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let lines = || text.lines().map(str::trim);
    let parent = lines().find_map(|line| line.strip_prefix("parentCID="));
    if parent.is_some_and(|id| !id.eq_ignore_ascii_case("ffffffff")) {
        return Err(refused("holds only the changes to another disk"));
    }
    let extents = lines()
        .filter(|line| {
            ["RW ", "RDONLY ", "NOACCESS "]
                .iter()
                .any(|access| line.starts_with(access))
        })
        .count();
    if extents != 1 {
        return Err(refused("is split over several files"));
    }
    Ok(())
}

/// The disk of a single-file sparse VMDK, stream-optimized included, as a stream of its grains.
///
/// # Errors
/// No sparse extent header, a disk split over several files or backed by another, or tables that point
/// outside the file.
pub fn source(source: Positional, len: u64) -> Result<Source, CodecError> {
    let mut header = header(&source, 0)?;
    check_descriptor(&source, &header, len)?;
    if header.directory == DIRECTORY_AT_END {
        let at = len
            .checked_sub(FOOTER_FROM_END)
            .ok_or_else(|| invalid("no footer"))?;
        header.directory = self::header(&source, at)?.directory;
    }
    if header.flags & COMPRESSED != 0 && header.packing != DEFLATE {
        return Err(refused("is packed by a method Bonk does not read"));
    }
    if !header.grain.is_power_of_two() || header.grain > MAX_GRAIN_SECTORS {
        return Err(invalid("grain size out of bounds").into());
    }
    let size = header
        .capacity
        .checked_mul(SECTOR)
        .ok_or_else(|| invalid("capacity out of bounds"))?;
    let tables = header
        .grain
        .checked_mul(header.per_table)
        .filter(|sectors| *sectors > 0 && header.per_table <= MAX_TABLE_ENTRIES)
        .map(|sectors| header.capacity.div_ceil(sectors))
        .filter(|tables| *tables <= MAX_TABLE_ENTRIES)
        .ok_or_else(|| invalid("grain tables out of bounds"))?;
    let directory = entries(&source, header.directory, tables, len)?;
    Ok(Source {
        reader: Box::new(Grains {
            source,
            len,
            directory,
            grain: header.grain * SECTOR,
            per_table: header.per_table,
            size,
            compressed: header.flags & COMPRESSED != 0,
            zeroed: header.flags & ZEROED_GRAINS != 0,
            position: 0,
            table: None,
            unpacked: None,
        }),
        format: Format::Vmdk,
        output_len: Some(size),
    })
}

fn entries(source: &Positional, sector: u64, count: u64, len: u64) -> io::Result<Vec<u32>> {
    let out = || invalid("table beyond the end of the file");
    let at = sector.checked_mul(SECTOR).ok_or_else(out)?;
    if at.checked_add(count * 4).is_none_or(|end| end > len) {
        return Err(out());
    }
    let mut bytes = vec![0u8; usize::try_from(count * 4).map_err(|_| out())?];
    source.read_exact_at(at, &mut bytes)?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|entry| u32::from_le_bytes(*entry))
        .collect())
}

struct Grains {
    source: Positional,
    len: u64,
    /// First sector of each grain table.
    directory: Vec<u32>,
    grain: u64,
    per_table: u64,
    size: u64,
    compressed: bool,
    zeroed: bool,
    position: u64,
    /// The grain table last read, with its index in the directory.
    table: Option<(usize, Vec<u32>)>,
    /// The compressed grain last inflated, with its index on the disk.
    unpacked: Option<(u64, Vec<u8>)>,
}

impl Grains {
    /// Zero for a grain no table maps.
    fn entry(&mut self, index: u64) -> io::Result<u32> {
        let far = |_| invalid("offset too large");
        let held = usize::try_from(index / self.per_table).map_err(far)?;
        let within = usize::try_from(index % self.per_table).map_err(far)?;
        let sector = self.directory.get(held).copied().unwrap_or(0);
        if sector == 0 {
            return Ok(0);
        }
        if self.table.as_ref().is_none_or(|(index, _)| *index != held) {
            let table = entries(&self.source, u64::from(sector), self.per_table, self.len)?;
            self.table = Some((held, table));
        }
        Ok(self.table.as_ref().map_or(0, |(_, table)| table[within]))
    }

    /// A compressed grain follows a marker: its first sector on the disk, then the length of its zlib stream.
    fn unpack(&mut self, index: u64, sector: u32) -> io::Result<()> {
        if self
            .unpacked
            .as_ref()
            .is_some_and(|(held, _)| *held == index)
        {
            return Ok(());
        }
        let at = u64::from(sector) * SECTOR;
        let mut marker = [0u8; MARKER_LEN as usize];
        if at + MARKER_LEN > self.len {
            return Err(invalid("compressed grain out of place"));
        }
        self.source.read_exact_at(at, &mut marker)?;
        let start = at + MARKER_LEN;
        let end = start + u64::from(u32_at(&marker, 8));
        if u64_at(&marker, 0) != index * (self.grain / SECTOR) || end > self.len {
            return Err(invalid("compressed grain out of place"));
        }
        let packed = Window::new(Arc::clone(&self.source), start, end);
        let mut plain = Vec::new();
        flate2::read::ZlibDecoder::new(packed)
            .take(self.grain + 1)
            .read_to_end(&mut plain)
            .map_err(|e| invalid(&format!("compressed grain: {e}")))?;
        // Only the last grain of the disk may hold less than a full grain.
        let wanted = self.grain.min(self.size.saturating_sub(index * self.grain));
        let held = plain.len() as u64;
        if held > self.grain || held < wanted {
            return Err(invalid("compressed grain of the wrong size"));
        }
        plain.resize(
            usize::try_from(self.grain).map_err(|_| invalid("grain too large"))?,
            0,
        );
        self.unpacked = Some((index, plain));
        Ok(())
    }
}

impl Read for Grains {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let within = self.position % self.grain;
        let left = (self.grain - within).min(self.size - self.position);
        let n = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        if n == 0 {
            return Ok(0);
        }
        let index = self.position / self.grain;
        let sector = self.entry(index)?;
        if sector == 0 || (sector == ZEROED && self.zeroed) {
            buf[..n].fill(0);
        } else if self.compressed {
            self.unpack(index, sector)?;
            let start = usize::try_from(within).map_err(|_| invalid("grain too large"))?;
            if let Some((_, plain)) = &self.unpacked {
                buf[..n].copy_from_slice(&plain[start..start + n]);
            }
        } else {
            let at = u64::from(sector) * SECTOR + within;
            if at + n as u64 > self.len {
                return Err(invalid("grain beyond the end of the file"));
            }
            self.source.read_exact_at(at, &mut buf[..n])?;
        }
        self.position += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests;
