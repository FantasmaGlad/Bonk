use std::io::{BufReader, Read};
use std::sync::Arc;

use super::archive::{Checked, choose};
use super::window::{Positional, Window};
use super::{CodecError, Format, Source};
use directory::{DEFLATE, LOCAL, LOCAL_LEN, STORED, invalid, u16_at, u32_at};

mod directory;
#[cfg(test)]
mod tests;

pub use directory::{Entry, entries};

/// The image of a zip archive, as a stream of its bytes once inflated.
///
/// # Errors
/// The archive is unreadable, holds no single image (see [`choose`]), or its image is encrypted or packed by
/// a method other than deflate.
pub fn source(source: Positional, len: u64, wanted: Option<&str>) -> Result<Source, CodecError> {
    let entries = entries(&*source, len)?;
    let files: Vec<&Entry> = entries
        .iter()
        .filter(|entry| !entry.name.ends_with('/'))
        .collect();
    let entry = *choose(&files, |entry| entry.name.as_str(), wanted)?;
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
        .map(|(position, end)| Window::new(Arc::clone(&source), position, end))
        .ok_or_else(|| invalid("entry beyond the end of the archive"))?;
    let packed = BufReader::with_capacity(64 * 1024, window);
    let plain: Box<dyn Read + Send> = match entry.method {
        STORED if entry.compressed == entry.size => Box::new(packed),
        STORED => return Err(invalid("stored entry with two sizes")),
        DEFLATE => Box::new(flate2::bufread::DeflateDecoder::new(packed)),
        _ => return Err(refused("is packed by a method Bonk does not read")),
    };
    Ok(Source {
        reader: Box::new(Checked::new(
            plain,
            Format::Zip,
            entry.size,
            Some(entry.crc32),
        )),
        format: Format::Zip,
        output_len: Some(entry.size),
    })
}
