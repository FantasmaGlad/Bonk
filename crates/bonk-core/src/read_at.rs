use std::io;

use crate::block::{BlockDevice, BlockError};

/// Rounds the read to the device block and returns exactly what was asked: the trait only accepts aligned
/// access.
pub fn read_range(dev: &dyn BlockDevice, offset: u64, len: u64) -> Result<Vec<u8>, BlockError> {
    let block = u64::from(dev.block_size());
    let size = dev.size();
    let out_of_range = || BlockError::OutOfRange { offset, len, size };
    // Offsets come from on-disk metadata: refuse before allocating, not after.
    let end = offset
        .checked_add(len)
        .filter(|&end| end <= size)
        .ok_or_else(out_of_range)?;
    let start = offset - offset % block;
    let aligned_end = end.div_ceil(block).saturating_mul(block).min(size);
    let mut buf = vec![0u8; usize::try_from(aligned_end - start).map_err(|_| out_of_range())?];
    dev.read_at(start, &mut buf)?;
    let skip = usize::try_from(offset - start).map_err(|_| out_of_range())?;
    buf.drain(..skip);
    buf.truncate(usize::try_from(len).map_err(|_| out_of_range())?);
    Ok(buf)
}

pub trait ReadAt {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()>;
}

impl ReadAt for [u8] {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let start = usize::try_from(offset).map_err(|_| io::ErrorKind::UnexpectedEof)?;
        let end = start
            .checked_add(buf.len())
            .filter(|end| *end <= self.len())
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        buf.copy_from_slice(&self[start..end]);
        Ok(())
    }
}

pub struct OnDevice<'a>(pub &'a dyn BlockDevice);

impl ReadAt for OnDevice<'_> {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let bytes = read_range(self.0, offset, buf.len() as u64).map_err(io::Error::other)?;
        buf.copy_from_slice(&bytes);
        Ok(())
    }
}

/// `Read` and `Seek` over positional reads, for readers written against a stream.
pub struct Cursor<'a, S: ReadAt + ?Sized> {
    source: &'a S,
    len: u64,
    position: u64,
}

impl<'a, S: ReadAt + ?Sized> Cursor<'a, S> {
    #[must_use]
    pub fn new(source: &'a S, len: u64) -> Self {
        Self {
            source,
            len,
            position: 0,
        }
    }
}

impl<S: ReadAt + ?Sized> io::Read for Cursor<'_, S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.len.saturating_sub(self.position);
        let n = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        self.source.read_exact_at(self.position, &mut buf[..n])?;
        self.position += n as u64;
        Ok(n)
    }
}

impl<S: ReadAt + ?Sized> io::Seek for Cursor<'_, S> {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        let target = match to {
            io::SeekFrom::Start(offset) => Some(offset),
            io::SeekFrom::End(delta) => self.len.checked_add_signed(delta),
            io::SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
        };
        self.position = target.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::MemoryDevice;

    #[test]
    fn range_outside_the_media_is_refused_without_allocation() -> Result<(), BlockError> {
        let dev = MemoryDevice::new(4096, 512)?;
        assert_eq!(read_range(&dev, 100, 200)?.len(), 200);
        assert_eq!(read_range(&dev, 4000, 96)?.len(), 96);
        for (offset, len) in [
            (4000, 97),
            (0, u64::MAX),
            (u64::MAX - 1, 2),
            (1 << 62, 1 << 40),
        ] {
            assert!(
                matches!(
                    read_range(&dev, offset, len),
                    Err(BlockError::OutOfRange { .. })
                ),
                "{offset} {len}"
            );
        }
        Ok(())
    }
}
