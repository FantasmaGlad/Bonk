// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::{BlockDevice, BlockError, MemoryDevice};

#[derive(Debug, Clone)]
pub struct SharedDevice {
    memory: Arc<Mutex<MemoryDevice>>,
    write_delay: Duration,
}

impl SharedDevice {
    pub fn new(size: u64, block_size: u32) -> Result<Self, BlockError> {
        Ok(Self {
            memory: Arc::new(Mutex::new(MemoryDevice::new(size, block_size)?)),
            write_delay: Duration::ZERO,
        })
    }

    #[must_use]
    pub fn with_write_delay(mut self, delay: Duration) -> Self {
        self.write_delay = delay;
        self
    }

    pub fn with_bytes<R>(&self, inspect: impl FnOnce(&[u8]) -> R) -> R {
        inspect(self.memory().as_bytes())
    }

    fn memory(&self) -> MutexGuard<'_, MemoryDevice> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl BlockDevice for SharedDevice {
    fn size(&self) -> u64 {
        self.memory().size()
    }

    fn block_size(&self) -> u32 {
        self.memory().block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        self.memory().read_at(offset, buf)
    }

    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
        if !self.write_delay.is_zero() {
            std::thread::sleep(self.write_delay);
        }
        self.memory().write_at(offset, data)
    }

    fn flush(&mut self) -> Result<(), BlockError> {
        Ok(())
    }
}
