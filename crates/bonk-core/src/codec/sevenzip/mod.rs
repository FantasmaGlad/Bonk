// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, BufReader, Read};
use std::sync::Arc;

use super::archive::{Checked, choose};
use super::window::{Positional, Window};
use super::{CodecError, DICTIONARY_MEMORY_KIB, Format, Source};
use bytes::{Bytes, invalid};
use header::{Archive, ENCODED_HEADER, File, HEADER};
use streams::{Item, Method, Streams};

mod bytes;
mod header;
mod streams;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
#[cfg(test)]
mod tests;

pub const MAGIC: &[u8] = &[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C];
const START_LEN: u64 = 32;
const MAX_HEADER: u64 = 64 << 20;
const MAX_ENCODED_LEVELS: usize = 4;
const COPY: &[u8] = &[0x00];
const LZMA: &[u8] = &[0x03, 0x01, 0x01];
const LZMA2: &[u8] = &[0x21];
const LZMA2_LARGEST: u8 = 40;

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from(u32_at(bytes, at)) | u64::from(u32_at(bytes, at + 4)) << 32
}

fn buffer(len: u64) -> Result<Vec<u8>, CodecError> {
    usize::try_from(len)
        .map(|len| vec![0u8; len])
        .map_err(|_| invalid("header beyond this system's memory"))
}

fn next_header(source: &Positional, len: u64) -> Result<Vec<u8>, CodecError> {
    let mut start = [0u8; START_LEN as usize];
    if len < START_LEN {
        return Err(invalid("archive shorter than its signature header"));
    }
    source.read_exact_at(0, &mut start)?;
    if !start.starts_with(MAGIC) || start[6] != 0 {
        return Err(invalid("unknown archive version"));
    }
    if crate::partition::crc32(&start[12..]) != u32_at(&start, 8) {
        return Err(invalid("damaged signature header"));
    }
    let (offset, size, crc) = (u64_at(&start, 12), u64_at(&start, 20), u32_at(&start, 28));
    if size == 0 {
        return Err(CodecError::Archive("the archive holds no file".to_owned()));
    }
    let position = START_LEN
        .checked_add(offset)
        .filter(|position| position.checked_add(size).is_some_and(|end| end <= len))
        .ok_or_else(|| invalid("header beyond the end of the archive"))?;
    if size > MAX_HEADER {
        return Err(invalid("header larger than Bonk reads"));
    }
    let mut header = buffer(size)?;
    source.read_exact_at(position, &mut header)?;
    if crate::partition::crc32(&header) != crc {
        return Err(invalid("damaged header"));
    }
    Ok(header)
}

fn archive(source: &Positional, len: u64) -> Result<Archive, CodecError> {
    let mut data = next_header(source, len)?;
    for _ in 0..MAX_ENCODED_LEVELS {
        let mut bytes = Bytes::new(&data);
        match bytes.byte()? {
            HEADER => return header::header(&mut bytes),
            ENCODED_HEADER => {
                let streams = streams::streams(&mut bytes)?;
                data = decoded_header(source, len, &streams)?;
            }
            _ => return Err(invalid("unknown header")),
        }
    }
    Err(invalid("header packed too many times"))
}

fn decoded_header(source: &Positional, len: u64, streams: &Streams) -> Result<Vec<u8>, CodecError> {
    let item = streams
        .items
        .first()
        .ok_or_else(|| invalid("packed header without data"))?;
    if item.size > MAX_HEADER {
        return Err(invalid("header larger than Bonk reads"));
    }
    let reader = folder(source, len, streams, item.folder, "the archive")?;
    let mut header = Vec::new();
    Checked::new(
        reader.take(item.size),
        Format::SevenZip,
        item.size,
        item.crc,
    )
    .read_to_end(&mut header)?;
    Ok(header)
}

fn refused(name: &str, why: &str) -> CodecError {
    CodecError::Archive(format!("{name} {why}: extract it with a system tool"))
}

fn pack_range(streams: &Streams, index: usize, len: u64) -> Result<(u64, u64), CodecError> {
    let first: usize = streams.folders[..index]
        .iter()
        .map(|folder| folder.packed)
        .sum();
    let size = *streams
        .pack_sizes
        .get(first)
        .ok_or_else(|| invalid("folder without its packed stream"))?;
    streams.pack_sizes[..first]
        .iter()
        .try_fold(START_LEN.checked_add(streams.pack_position), |at, size| {
            at.map(|at| at.checked_add(*size))
        })
        .flatten()
        .and_then(|start| Some((start, start.checked_add(size)?)))
        .filter(|(_, end)| *end <= len)
        .ok_or_else(|| invalid("packed stream beyond the end of the archive"))
}

fn folder(
    source: &Positional,
    len: u64,
    streams: &Streams,
    index: usize,
    name: &str,
) -> Result<Box<dyn Read + Send>, CodecError> {
    let folder = streams
        .folders
        .get(index)
        .ok_or_else(|| invalid("file without its folder"))?;
    let coder = match &folder.method {
        Method::One(coder) => coder,
        Method::Encrypted => return Err(refused(name, "is encrypted")),
        Method::Chain => {
            return Err(refused(
                name,
                "is packed by a chain of methods Bonk does not read",
            ));
        }
    };
    let (start, end) = pack_range(streams, index, len)?;
    let packed = BufReader::with_capacity(64 * 1024, Window::new(Arc::clone(source), start, end));
    match coder.id.as_slice() {
        COPY => Ok(Box::new(packed)),
        LZMA => lzma(packed, &coder.properties, folder.size, name),
        LZMA2 => lzma2(packed, &coder.properties, name),
        _ => Err(refused(name, "is packed by a method Bonk does not read")),
    }
}

fn too_large(name: &str) -> CodecError {
    refused(
        name,
        "needs a dictionary larger than the memory Bonk gives a decoder",
    )
}

fn lzma(
    packed: impl Read + Send + 'static,
    properties: &[u8],
    size: u64,
    name: &str,
) -> Result<Box<dyn Read + Send>, CodecError> {
    let [byte, d0, d1, d2, d3] = *properties else {
        return Err(invalid("LZMA properties of a wrong length"));
    };
    let dictionary = u32::from_le_bytes([d0, d1, d2, d3]);
    let memory = lzma_rust2::lzma_get_memory_usage_by_props(dictionary, byte)
        .map_err(|_| invalid("wrong LZMA properties"))?;
    if memory > DICTIONARY_MEMORY_KIB {
        return Err(too_large(name));
    }
    let reader = lzma_rust2::LzmaReader::new_with_props(packed, size, byte, dictionary, None)
        .map_err(CodecError::Io)?;
    Ok(Box::new(reader))
}

fn lzma2(
    packed: impl Read + Send + 'static,
    properties: &[u8],
    name: &str,
) -> Result<Box<dyn Read + Send>, CodecError> {
    let [byte] = *properties else {
        return Err(invalid("LZMA2 properties of a wrong length"));
    };
    let dictionary = match byte {
        LZMA2_LARGEST => u32::MAX,
        0..LZMA2_LARGEST => (2 | u32::from(byte & 1)) << (byte / 2 + 11),
        _ => return Err(invalid("wrong LZMA2 dictionary size")),
    };
    if lzma_rust2::lzma2_get_memory_usage(dictionary) > DICTIONARY_MEMORY_KIB {
        return Err(too_large(name));
    }
    Ok(Box::new(lzma_rust2::Lzma2Reader::new(
        packed, dictionary, None,
    )))
}

struct Skipped<R> {
    inner: R,
    skip: u64,
}

impl<R: Read> Read for Skipped<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.skip > 0 {
            let wanted = self.skip;
            if io::copy(&mut (&mut self.inner).take(wanted), &mut io::sink())? != wanted {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "7z: folder shorter than its files",
                ));
            }
            self.skip = 0;
        }
        self.inner.read(buf)
    }
}

fn candidates(archive: &Archive) -> Result<Vec<(&File, Option<&Item>)>, CodecError> {
    let mut items = archive.streams.items.iter();
    let mut found = Vec::new();
    for file in &archive.files {
        let item = if file.stream {
            Some(
                items
                    .next()
                    .ok_or_else(|| invalid("more files than streams"))?,
            )
        } else {
            None
        };
        if !file.directory {
            found.push((file, item));
        }
    }
    Ok(found)
}

pub fn source(source: Positional, len: u64, wanted: Option<&str>) -> Result<Source, CodecError> {
    let archive = archive(&source, len)?;
    let files = candidates(&archive)?;
    let (file, item) = *choose(&files, |(file, _)| file.name.as_str(), wanted)?;
    let Some(item) = item else {
        return Ok(Source {
            reader: Box::new(io::empty()),
            format: Format::SevenZip,
            output_len: Some(0),
        });
    };
    let unpacked = folder(&source, len, &archive.streams, item.folder, &file.name)?;
    let skipped = Skipped {
        inner: unpacked,
        skip: item.offset,
    };
    Ok(Source {
        reader: Box::new(Checked::new(
            skipped.take(item.size),
            Format::SevenZip,
            item.size,
            item.crc,
        )),
        format: Format::SevenZip,
        output_len: Some(item.size),
    })
}
