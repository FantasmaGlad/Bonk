// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, BufRead};

use super::invalid;

pub(super) struct Bits<R> {
    source: R,
    buffer: u64,
    count: u32,
}

impl<R: BufRead> Bits<R> {
    pub(super) fn new(source: R) -> Self {
        Self {
            source,
            buffer: 0,
            count: 0,
        }
    }

    fn fill(&mut self, wanted: u32) -> io::Result<()> {
        while self.count < wanted {
            let available = self.source.fill_buf()?;
            if available.is_empty() {
                return Err(invalid("stream ends inside a block"));
            }
            let taken = available.len().min(((64 - self.count) / 8) as usize);
            for &byte in &available[..taken] {
                self.buffer = (self.buffer << 8) | u64::from(byte);
            }
            self.count += 8 * taken as u32;
            self.source.consume(taken);
        }
        Ok(())
    }

    pub(super) fn peek(&mut self, width: u32) -> io::Result<u32> {
        self.fill(width)?;
        let value = (self.buffer >> (self.count - width)) & ((1u64 << width) - 1);
        Ok(u32::try_from(value).unwrap_or(u32::MAX))
    }

    pub(super) fn skip(&mut self, width: u32) {
        self.count -= width;
    }

    pub(super) fn read(&mut self, width: u32) -> io::Result<u32> {
        debug_assert!(width <= 32);
        if width == 0 {
            return Ok(0);
        }
        self.fill(width)?;
        self.count -= width;
        let value = (self.buffer >> self.count) & ((1u64 << width) - 1);
        Ok(u32::try_from(value).unwrap_or(u32::MAX))
    }

    pub(super) fn bit(&mut self) -> io::Result<bool> {
        Ok(self.read(1)? == 1)
    }

    pub(super) fn read48(&mut self) -> io::Result<u64> {
        let high = u64::from(self.read(24)?);
        Ok((high << 24) | u64::from(self.read(24)?))
    }

    pub(super) fn align(&mut self) {
        self.count -= self.count % 8;
    }

    pub(super) fn at_end(&mut self) -> io::Result<bool> {
        Ok(self.count == 0 && self.source.fill_buf()?.is_empty())
    }
}
