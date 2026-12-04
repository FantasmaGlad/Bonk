use crate::block::{BlockDevice, BlockError};

// Bounds what the system cache holds: progress follows what reached the drive, not memory.
pub const FLUSH_EVERY: u64 = 16 * 1024 * 1024;

/// Flushes the device every [`FLUSH_EVERY`] bytes written.
pub struct PacedFlush<'a> {
    device: &'a mut dyn BlockDevice,
    unflushed: u64,
}

impl<'a> PacedFlush<'a> {
    pub fn new(device: &'a mut dyn BlockDevice) -> Self {
        Self {
            device,
            unflushed: 0,
        }
    }
}

impl BlockDevice for PacedFlush<'_> {
    fn size(&self) -> u64 {
        self.device.size()
    }

    fn block_size(&self) -> u32 {
        self.device.block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        self.device.read_at(offset, buf)
    }

    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
        self.device.write_at(offset, data)?;
        self.unflushed += data.len() as u64;
        if self.unflushed >= FLUSH_EVERY {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), BlockError> {
        self.device.flush()?;
        self.unflushed = 0;
        Ok(())
    }

    fn drop_cache(&mut self) -> Result<(), BlockError> {
        self.device.drop_cache()
    }
}
