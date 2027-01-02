// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::{BlockDevice, BlockError};

struct Amendment {
    offset: u64,
    before: Vec<u8>,
    after: Vec<u8>,
}

impl Amendment {
    fn undo(&self, offset: u64, buf: &mut [u8]) {
        let from = self.offset.max(offset);
        let to = (self.offset + self.after.len() as u64).min(offset + buf.len() as u64);
        if from >= to {
            return;
        }
        let within = |start: u64| {
            let at = |position: u64| usize::try_from(position - start).unwrap_or(usize::MAX);
            at(from)..at(to)
        };
        let changed = self.before[within(self.offset)]
            .iter()
            .zip(&self.after[within(self.offset)]);
        for (byte, (before, after)) in buf[within(offset)].iter_mut().zip(changed) {
            *byte = if byte == after { *before } else { !before };
        }
    }
}

pub(super) struct Amended<'a> {
    device: &'a mut dyn BlockDevice,
    amendments: Vec<Amendment>,
    undone: bool,
}

impl<'a> Amended<'a> {
    pub(super) fn new(device: &'a mut dyn BlockDevice) -> Self {
        Self {
            device,
            amendments: Vec::new(),
            undone: false,
        }
    }

    pub(super) fn read_as_the_image(&mut self) -> &mut Self {
        self.undone = true;
        self
    }
}

impl BlockDevice for Amended<'_> {
    fn size(&self) -> u64 {
        self.device.size()
    }

    fn block_size(&self) -> u32 {
        self.device.block_size()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        self.device.read_at(offset, buf)?;
        if self.undone {
            for amendment in self.amendments.iter().rev() {
                amendment.undo(offset, buf);
            }
        }
        Ok(())
    }

    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
        let mut before = vec![0; data.len()];
        self.device.read_at(offset, &mut before)?;
        self.device.write_at(offset, data)?;
        self.amendments.push(Amendment {
            offset,
            before,
            after: data.to_vec(),
        });
        Ok(())
    }

    fn flush(&mut self) -> Result<(), BlockError> {
        self.device.flush()
    }

    fn drop_cache(&mut self) -> Result<(), BlockError> {
        self.device.drop_cache()
    }
}

#[cfg(test)]
mod tests {
    use bonk_core::MemoryDevice;
    use bonk_core::write::{Control, DEFAULT_CHUNK, hash_stream, verify, write_image};

    use super::*;

    const LENGTH: usize = 8 * 512;

    fn read_back(
        amend: impl Fn(&mut Amended<'_>) -> Result<(), BlockError>,
        spoil: impl Fn(&mut MemoryDevice) -> Result<(), BlockError>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let image: Vec<u8> = (0..LENGTH).map(|i| (i % 251) as u8).collect();
        let sha256 = hash_stream(&mut &image[..], None, DEFAULT_CHUNK, &mut |_| {
            Control::Continue
        })?;
        let mut device = MemoryDevice::new(64 << 10, 512)?;
        write_image(
            &mut &image[..],
            &mut device,
            None,
            DEFAULT_CHUNK,
            &mut |_| Control::Continue,
        )?;
        let amendments = {
            let mut amended = Amended::new(&mut device);
            amend(&mut amended)?;
            amended.amendments
        };
        spoil(&mut device)?;
        let mut amended = Amended {
            device: &mut device,
            amendments,
            undone: false,
        };
        let length = LENGTH as u64;
        let found = verify(
            amended.read_as_the_image(),
            length,
            &sha256,
            1024,
            &mut |_| Control::Continue,
        );
        Ok(found.is_ok())
    }

    fn first_sector(device: &mut Amended<'_>) -> Result<(), BlockError> {
        device.write_at(0, &[0xA5; 512])
    }

    fn put(device: &mut MemoryDevice, offset: u64, byte: u8) -> Result<(), BlockError> {
        let sector = offset / 512 * 512;
        let mut block = [0; 512];
        device.read_at(sector, &mut block)?;
        block[(offset - sector) as usize] = byte;
        device.write_at(sector, &block)
    }

    #[test]
    fn the_read_back_covers_what_was_amended() -> Result<(), Box<dyn std::error::Error>> {
        assert!(read_back(first_sector, |_| Ok(()))?);
        assert!(!read_back(first_sector, |device| put(device, 7, 0x11))?);
        assert!(!read_back(first_sector, |device| put(device, 513, 0x11))?);
        let not_kept = |device: &mut MemoryDevice| {
            let image: Vec<u8> = (0..512).map(|i| (i % 251) as u8).collect();
            device.write_at(0, &image)
        };
        assert!(
            !read_back(first_sector, not_kept)?,
            "the sector of before is not the one expected"
        );
        Ok(())
    }

    #[test]
    fn amendments_over_one_another_are_undone_in_turn() -> Result<(), Box<dyn std::error::Error>> {
        let twice = |device: &mut Amended<'_>| {
            device.write_at(0, &[0xA5; 1024])?;
            device.write_at(512, &[0x5A; 1024])?;
            device.write_at(60 << 10, &[1; 512])
        };
        assert!(read_back(twice, |_| Ok(()))?);
        assert!(!read_back(twice, |device| put(device, 600, 0xA5))?);
        Ok(())
    }
}
