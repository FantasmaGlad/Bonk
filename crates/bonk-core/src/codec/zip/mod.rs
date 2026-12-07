use std::io::{self, BufReader, Read};
use std::sync::Arc;

use super::{CodecError, Format, Source};
use crate::read_at::ReadAt;
use directory::{DEFLATE, LOCAL, LOCAL_LEN, STORED, invalid, u16_at, u32_at};

mod directory;
#[cfg(test)]
mod tests;

pub use directory::{Entry, entries};

const IMAGE_SUFFIXES: [&str; 8] = [
    ".img", ".iso", ".raw", ".bin", ".dd", ".wic", ".usb", ".hddimg",
];
const LISTED: usize = 12;

type Positional = Arc<dyn ReadAt + Send + Sync>;

fn is_image_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    IMAGE_SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
}

fn listed(files: &[&Entry]) -> String {
    let mut names: Vec<&str> = files
        .iter()
        .take(LISTED)
        .map(|entry| entry.name.as_str())
        .collect();
    if files.len() > LISTED {
        names.push("...");
    }
    names.join(", ")
}

/// The entry `wanted` names; without a name, the only file, or the only one named like an image.
///
/// # Errors
/// No file answers, or several could be the image: the message names them.
pub fn choose<'a>(entries: &'a [Entry], wanted: Option<&str>) -> Result<&'a Entry, CodecError> {
    let files: Vec<&Entry> = entries
        .iter()
        .filter(|entry| !entry.name.ends_with('/'))
        .collect();
    if let Some(name) = wanted {
        return files
            .iter()
            .copied()
            .find(|entry| entry.name == name)
            .ok_or_else(|| {
                CodecError::Archive(format!(
                    "no file named {name} in the archive; it holds: {}",
                    listed(&files)
                ))
            });
    }
    let images: Vec<&Entry> = files
        .iter()
        .copied()
        .filter(|entry| is_image_name(&entry.name))
        .collect();
    match (files.as_slice(), images.as_slice()) {
        ([only], _) | (_, [only]) => Ok(only),
        ([], _) => Err(CodecError::Archive("the archive holds no file".to_owned())),
        _ => Err(CodecError::Archive(format!(
            "the archive holds several files, name the image among {}",
            listed(&files)
        ))),
    }
}

struct Window {
    source: Positional,
    position: u64,
    end: u64,
}

impl Read for Window {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.end - self.position;
        let n = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        self.source.read_exact_at(self.position, &mut buf[..n])?;
        self.position += n as u64;
        Ok(n)
    }
}

/// Fails the read that would end an entry whose length or CRC-32 differs from the directory's.
struct Checked<R> {
    inner: R,
    crc: flate2::Crc,
    left: u64,
    expected: u32,
}

impl<R: Read> Read for Checked<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let wrong = |what| io::Error::new(io::ErrorKind::InvalidData, format!("zip: {what}"));
        if buf.is_empty() {
            return Ok(0);
        }
        let n = self.inner.read(buf)?;
        if n as u64 > self.left {
            return Err(wrong("entry longer than its directory says"));
        }
        if n == 0 && self.left > 0 {
            return Err(wrong("entry shorter than its directory says"));
        }
        self.crc.update(&buf[..n]);
        self.left -= n as u64;
        if n > 0 && self.left == 0 && self.crc.sum() != self.expected {
            return Err(wrong("wrong CRC-32"));
        }
        Ok(n)
    }
}

/// The image of a zip archive, as a stream of its bytes once inflated.
///
/// # Errors
/// The archive is unreadable, holds no single image (see [`choose`]), or its image is encrypted or packed by
/// a method other than deflate.
pub fn source(source: Positional, len: u64, wanted: Option<&str>) -> Result<Source, CodecError> {
    let entries = entries(&*source, len)?;
    let entry = choose(&entries, wanted)?;
    let refused = |why: &str| {
        CodecError::Archive(format!(
            "{} {why}: extract it with a system tool",
            entry.name
        ))
    };
    if entry.encrypted {
        return Err(refused("is encrypted"));
    }
    let mut local = [0u8; LOCAL_LEN];
    source.read_exact_at(entry.local_offset, &mut local)?;
    if u32_at(&local, 0) != LOCAL {
        return Err(invalid("entry without a local header"));
    }
    let skipped = LOCAL_LEN as u64 + u64::from(u16_at(&local, 26)) + u64::from(u16_at(&local, 28));
    let window = entry
        .local_offset
        .checked_add(skipped)
        .and_then(|start| Some((start, start.checked_add(entry.compressed)?)))
        .filter(|(_, end)| *end <= len)
        .map(|(position, end)| Window {
            source: Arc::clone(&source),
            position,
            end,
        })
        .ok_or_else(|| invalid("entry beyond the end of the archive"))?;
    let packed = BufReader::with_capacity(64 * 1024, window);
    let plain: Box<dyn Read + Send> = match entry.method {
        STORED if entry.compressed == entry.size => Box::new(packed),
        STORED => return Err(invalid("stored entry with two sizes")),
        DEFLATE => Box::new(flate2::bufread::DeflateDecoder::new(packed)),
        _ => return Err(refused("is packed by a method Bonk does not read")),
    };
    Ok(Source {
        reader: Box::new(Checked {
            inner: plain,
            crc: flate2::Crc::new(),
            left: entry.size,
            expected: entry.crc32,
        }),
        format: Format::Zip,
        output_len: Some(entry.size),
    })
}
