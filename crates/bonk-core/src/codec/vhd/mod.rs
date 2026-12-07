use std::io::{self, Read};

use super::window::{Positional, Window};
use super::{CodecError, Format, Source};

pub const FOOTER_LEN: u64 = 512;
const FOOTER: &[u8; 8] = b"conectix";
const FOOTER_CHECKSUM: usize = 64;
const HEADER: &[u8; 8] = b"cxsparse";
const HEADER_LEN: usize = 1024;
const HEADER_CHECKSUM: usize = 36;
const SECTOR: u64 = 512;
const FIXED: u32 = 2;
const DYNAMIC: u32 = 3;
const DIFFERENCING: u32 = 4;
const UNALLOCATED: u32 = u32::MAX;
/// Blocks are 2 MiB by default; a table this large maps 32 TiB of them.
const MAX_TABLE_ENTRIES: u64 = 16 << 20;

fn invalid(what: &str) -> CodecError {
    CodecError::Io(io::Error::new(
        io::ErrorKind::InvalidData,
        format!("vhd: {what}"),
    ))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from(u32_at(bytes, at)) << 32 | u64::from(u32_at(bytes, at + 4))
}

/// One's complement of the sum of every byte but the checksum's own.
fn checksum_holds(record: &[u8], at: usize) -> bool {
    let sum = record
        .iter()
        .enumerate()
        .filter(|(index, _)| !(at..at + 4).contains(index))
        .fold(0u32, |sum, (_, byte)| sum.wrapping_add(u32::from(*byte)));
    !sum == u32_at(record, at)
}

/// Whether `sector`, the last of a file, is the footer that ends every VHD.
#[must_use]
pub fn is_footer(sector: &[u8; FOOTER_LEN as usize]) -> bool {
    sector.starts_with(FOOTER) && checksum_holds(sector, FOOTER_CHECKSUM)
}

/// The disk of a VHD file, fixed or dynamic, as a stream of its sectors, unallocated ones as zeros.
///
/// # Errors
/// No valid footer, a differencing disk, or tables that point outside the file.
pub fn source(source: Positional, len: u64) -> Result<Source, CodecError> {
    let mut footer = [0u8; FOOTER_LEN as usize];
    let data_len = len
        .checked_sub(FOOTER_LEN)
        .ok_or_else(|| invalid("no footer"))?;
    source.read_exact_at(data_len, &mut footer)?;
    if !is_footer(&footer) {
        return Err(invalid("no footer"));
    }
    let size = u64_at(&footer, 48);
    let reader: Box<dyn Read + Send> = match u32_at(&footer, 60) {
        FIXED if size <= data_len => Box::new(Window::new(source, 0, size)),
        FIXED => return Err(invalid("disk larger than its file")),
        DYNAMIC => Box::new(sparse(source, data_len, size, u64_at(&footer, 16))?),
        DIFFERENCING => {
            return Err(CodecError::Archive(
                "differencing VHD, which holds only the changes to another disk: merge it into its parent first"
                    .to_owned(),
            ));
        }
        _ => return Err(invalid("unknown disk type")),
    };
    Ok(Source {
        reader,
        format: Format::Vhd,
        output_len: Some(size),
    })
}

struct Sparse {
    source: Positional,
    /// First sector of each block in the file, bitmap first.
    table: Vec<u32>,
    block: u64,
    bitmap: u64,
    size: u64,
    data_len: u64,
    position: u64,
}

fn sparse(source: Positional, data_len: u64, size: u64, at: u64) -> Result<Sparse, CodecError> {
    let mut header = [0u8; HEADER_LEN];
    source.read_exact_at(at, &mut header)?;
    if !header.starts_with(HEADER) || !checksum_holds(&header, HEADER_CHECKSUM) {
        return Err(invalid("no dynamic disk header"));
    }
    let block = u64::from(u32_at(&header, 32));
    let entries = u64::from(u32_at(&header, 28));
    if !block.is_power_of_two() || block < SECTOR {
        return Err(invalid("block size not a power of two"));
    }
    if entries > MAX_TABLE_ENTRIES || size.div_ceil(block) > entries {
        return Err(invalid("block table out of bounds"));
    }
    let table_at = u64_at(&header, 16);
    let fits = table_at
        .checked_add(entries * 4)
        .is_some_and(|end| end <= data_len);
    let mut bytes =
        vec![0u8; usize::try_from(entries * 4).map_err(|_| invalid("block table out of bounds"))?];
    if !fits {
        return Err(invalid("block table out of bounds"));
    }
    source.read_exact_at(table_at, &mut bytes)?;
    Ok(Sparse {
        source,
        table: bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|entry| u32::from_be_bytes(*entry))
            .collect(),
        block,
        // One bit per sector of the block, padded to a whole sector.
        bitmap: (block / SECTOR).div_ceil(8).next_multiple_of(SECTOR),
        size,
        data_len,
        position: 0,
    })
}

impl Read for Sparse {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let within = self.position % self.block;
        let left = (self.block - within).min(self.size - self.position);
        let n = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        let index = usize::try_from(self.position / self.block).unwrap_or(usize::MAX);
        match self.table.get(index).copied() {
            _ if n == 0 => {}
            None | Some(UNALLOCATED) => buf[..n].fill(0),
            Some(sector) => {
                let at = u64::from(sector) * SECTOR + self.bitmap + within;
                if at + n as u64 > self.data_len {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "vhd: block beyond the end of the file",
                    ));
                }
                self.source.read_exact_at(at, &mut buf[..n])?;
            }
        }
        self.position += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests;
