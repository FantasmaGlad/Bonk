// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![no_main]

use bonk_core::block::BlockDevice;
use bonk_core::msc::{BulkError, BulkTransport, Direction, UsbDisk};
use libfuzzer_sys::fuzz_target;

const CBW_LEN: usize = 31;
const LARGEST_BLOCK: u32 = 4096;

struct Drive<'a> {
    answers: &'a [u8],
    tag: [u8; 4],
    sends_data: bool,
}

impl Drive<'_> {
    fn next(&mut self) -> Result<u8, BulkError> {
        let (first, rest) = self.answers.split_first().ok_or(BulkError::Disconnected)?;
        self.answers = rest;
        Ok(*first)
    }

    fn data(&mut self, buf: &mut [u8]) -> Result<usize, BulkError> {
        self.sends_data = false;
        let length = match self.next()? {
            0xFF => buf.len(),
            0xFE => return Err(BulkError::Stall),
            length => buf.len().min(usize::from(length)),
        };
        for byte in &mut buf[..length.min(self.answers.len())] {
            *byte = self.next()?;
        }
        Ok(length)
    }

    fn status(&mut self, buf: &mut [u8]) -> Result<usize, BulkError> {
        let mut csw = [0; 13];
        csw[..4].copy_from_slice(b"USBS");
        csw[4..8].copy_from_slice(&self.tag);
        csw[8] = self.next()?;
        csw[12] = self.next()?;
        let length = buf.len().min(csw.len());
        buf[..length].copy_from_slice(&csw[..length]);
        Ok(length)
    }
}

impl BulkTransport for Drive<'_> {
    fn send(&mut self, data: &[u8]) -> Result<(), BulkError> {
        if data.len() == CBW_LEN && data.starts_with(b"USBC") {
            self.tag.copy_from_slice(&data[4..8]);
            self.sends_data = data[12] & 0x80 != 0;
        }
        Ok(())
    }

    fn receive(&mut self, buf: &mut [u8]) -> Result<usize, BulkError> {
        if self.sends_data {
            self.data(buf)
        } else {
            self.status(buf)
        }
    }

    fn clear_halt(&mut self, _: Direction) -> Result<(), BulkError> {
        Ok(())
    }

    fn reset(&mut self) -> Result<(), BulkError> {
        Ok(())
    }
}

fuzz_target!(|data: &[u8]| {
    let drive = Drive {
        answers: data,
        tag: [0; 4],
        sends_data: false,
    };
    let Ok(mut disk) = UsbDisk::open(drive) else {
        return;
    };
    if disk.block_size() > LARGEST_BLOCK {
        return;
    }
    let mut block = vec![0; disk.block_size() as usize];
    let _ = disk.write_at(0, &block);
    let _ = disk.flush();
    let _ = disk.flush();
    let _ = disk.read_at(0, &mut block);
});
