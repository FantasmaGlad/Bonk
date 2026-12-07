use std::io;

use crate::codec::CodecError;
use crate::read_at::ReadAt;

const END: u32 = 0x0605_4B50;
const END_LEN: usize = 22;
const MAX_COMMENT: u64 = 65_535;
const ZIP64_LOCATOR: u32 = 0x0706_4B50;
const ZIP64_LOCATOR_LEN: u64 = 20;
const ZIP64_END: u32 = 0x0606_4B50;
const ZIP64_END_LEN: usize = 56;
const CENTRAL: u32 = 0x0201_4B50;
const CENTRAL_LEN: usize = 46;
pub(super) const LOCAL: u32 = 0x0403_4B50;
pub(super) const LOCAL_LEN: usize = 30;
/// A directory of a million entries stays under this; the size is read from the archive before allocating.
const MAX_DIRECTORY: u64 = 64 << 20;
const ZIP64_EXTRA: u16 = 1;
const ENCRYPTED: u16 = 1;
pub(super) const STORED: u16 = 0;
pub(super) const DEFLATE: u16 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub(super) compressed: u64,
    pub(super) method: u16,
    pub(super) encrypted: bool,
    pub(super) crc32: u32,
    pub(super) local_offset: u64,
}

pub(super) fn invalid(what: &str) -> CodecError {
    CodecError::Io(io::Error::new(
        io::ErrorKind::InvalidData,
        format!("zip: {what}"),
    ))
}

pub(super) fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

pub(super) fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from(u32_at(bytes, at)) | u64::from(u32_at(bytes, at + 4)) << 32
}

fn index(value: u64) -> Result<usize, CodecError> {
    usize::try_from(value).map_err(|_| invalid("offset beyond this system's memory"))
}

struct Directory {
    offset: u64,
    size: u64,
    entries: u64,
}

fn directory(source: &dyn ReadAt, len: u64) -> Result<Directory, CodecError> {
    let tail_len = len.min(END_LEN as u64 + MAX_COMMENT);
    let tail_start = len - tail_len;
    let mut tail = vec![0u8; index(tail_len)?];
    source.read_exact_at(tail_start, &mut tail)?;
    let at = (0..=tail.len().saturating_sub(END_LEN))
        .rev()
        .find(|&at| tail.len() >= END_LEN && u32_at(&tail, at) == END)
        .ok_or_else(|| invalid("no end of central directory"))?;
    let end = &tail[at..at + END_LEN];
    if u16_at(end, 4) != 0 || u16_at(end, 6) != 0 {
        return Err(CodecError::Archive(
            "the archive is split over several files: join it with a system tool".to_owned(),
        ));
    }
    let mut found = Directory {
        entries: u64::from(u16_at(end, 10)),
        size: u64::from(u32_at(end, 12)),
        offset: u64::from(u32_at(end, 16)),
    };
    if found.entries == u64::from(u16::MAX)
        || found.size == u64::from(u32::MAX)
        || found.offset == u64::from(u32::MAX)
    {
        found = zip64_directory(source, tail_start + at as u64)?;
    }
    let fits = found
        .offset
        .checked_add(found.size)
        .is_some_and(|end| end <= len);
    if !fits || found.size > MAX_DIRECTORY || found.entries > found.size / CENTRAL_LEN as u64 {
        return Err(invalid("central directory out of bounds"));
    }
    Ok(found)
}

fn zip64_directory(source: &dyn ReadAt, end_offset: u64) -> Result<Directory, CodecError> {
    let missing = || invalid("zip64 end of central directory missing");
    let mut locator = [0u8; ZIP64_LOCATOR_LEN as usize];
    let at = end_offset
        .checked_sub(ZIP64_LOCATOR_LEN)
        .ok_or_else(missing)?;
    source.read_exact_at(at, &mut locator)?;
    if u32_at(&locator, 0) != ZIP64_LOCATOR {
        return Err(missing());
    }
    let mut record = [0u8; ZIP64_END_LEN];
    source.read_exact_at(u64_at(&locator, 8), &mut record)?;
    if u32_at(&record, 0) != ZIP64_END {
        return Err(missing());
    }
    Ok(Directory {
        entries: u64_at(&record, 32),
        size: u64_at(&record, 40),
        offset: u64_at(&record, 48),
    })
}

/// # Errors
/// The archive has no readable central directory, or is split over several files.
pub fn entries(source: &dyn ReadAt, len: u64) -> Result<Vec<Entry>, CodecError> {
    let found = directory(source, len)?;
    let mut bytes = vec![0u8; index(found.size)?];
    source.read_exact_at(found.offset, &mut bytes)?;
    let cut = || invalid("central directory cut short");
    let mut entries = Vec::new();
    let mut at = 0usize;
    for _ in 0..found.entries {
        let header = bytes
            .get(at..at + CENTRAL_LEN)
            .filter(|header| u32_at(header, 0) == CENTRAL)
            .ok_or_else(cut)?;
        let name_end = at + CENTRAL_LEN + usize::from(u16_at(header, 28));
        let extra_end = name_end + usize::from(u16_at(header, 30));
        let name = bytes.get(at + CENTRAL_LEN..name_end).ok_or_else(cut)?;
        let extra = bytes.get(name_end..extra_end).ok_or_else(cut)?;
        let mut entry = Entry {
            name: String::from_utf8_lossy(name).into_owned(),
            encrypted: u16_at(header, 8) & ENCRYPTED != 0,
            method: u16_at(header, 10),
            crc32: u32_at(header, 16),
            compressed: u64::from(u32_at(header, 20)),
            size: u64::from(u32_at(header, 24)),
            local_offset: u64::from(u32_at(header, 42)),
        };
        widen(&mut entry, extra)?;
        entries.push(entry);
        at = extra_end + usize::from(u16_at(header, 32));
    }
    Ok(entries)
}

/// The zip64 extra field holds, in this order, only the values that overflow their 32-bit field.
fn widen(entry: &mut Entry, extra: &[u8]) -> Result<(), CodecError> {
    let mut rest = extra;
    while rest.len() >= 4 {
        let body = rest
            .get(4..4 + usize::from(u16_at(rest, 2)))
            .ok_or_else(|| invalid("extra field cut short"))?;
        if u16_at(rest, 0) == ZIP64_EXTRA {
            let mut values = body
                .as_chunks::<8>()
                .0
                .iter()
                .map(|value| u64::from_le_bytes(*value));
            for field in [
                &mut entry.size,
                &mut entry.compressed,
                &mut entry.local_offset,
            ] {
                if *field == u64::from(u32::MAX) {
                    *field = values
                        .next()
                        .ok_or_else(|| invalid("zip64 field missing"))?;
                }
            }
            return Ok(());
        }
        rest = &rest[4 + body.len()..];
    }
    Ok(())
}
