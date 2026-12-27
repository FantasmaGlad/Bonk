// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod bits;
mod block;
mod huffman;
mod output;
#[cfg(test)]
mod tests;

use std::io::{self, BufRead, Read};

use bits::Bits;
use output::Output;

const BLOCK_MAGIC: u64 = 0x3141_5926_5359;
const END_MAGIC: u64 = 0x1772_4538_5090;
const BLOCK_UNIT: usize = 100_000;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("bzip2: {message}"))
}

pub struct Bzip2Reader<R> {
    bits: Bits<R>,
    max_len: usize,
    combined: u32,
    block: Option<Output>,
    done: bool,
}

impl<R: BufRead> Bzip2Reader<R> {
    pub fn new(source: R) -> io::Result<Self> {
        let mut bits = Bits::new(source);
        let max_len = stream_header(&mut bits)?;
        Ok(Self {
            bits,
            max_len,
            combined: 0,
            block: None,
            done: false,
        })
    }

    fn next_block(&mut self) -> io::Result<bool> {
        loop {
            match self.bits.read48()? {
                BLOCK_MAGIC => {
                    self.block = Some(block::read(&mut self.bits, self.max_len)?);
                    return Ok(true);
                }
                END_MAGIC => {
                    if self.bits.read(32)? != self.combined {
                        return Err(invalid("stream CRC does not match its blocks"));
                    }
                    self.bits.align();
                    if self.bits.at_end()? {
                        return Ok(false);
                    }
                    self.max_len = stream_header(&mut self.bits)?;
                    self.combined = 0;
                }
                _ => return Err(invalid("block signature missing")),
            }
        }
    }
}

fn stream_header<R: BufRead>(bits: &mut Bits<R>) -> io::Result<usize> {
    let magic = bits.read(24)?;
    let level = bits.read(8)?;
    if magic != u32::from_be_bytes([0, b'B', b'Z', b'h']) {
        return Err(invalid(
            "data after the end of the stream is not a bzip2 stream",
        ));
    }
    match u8::try_from(level) {
        Ok(digit @ b'1'..=b'9') => Ok(usize::from(digit - b'0') * BLOCK_UNIT),
        _ => Err(invalid("block size out of range")),
    }
}

impl<R: BufRead> Read for Bzip2Reader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if let Some(block) = &mut self.block {
                let written = block.fill(buf);
                if written > 0 {
                    return Ok(written);
                }
                let crc = block.finish()?;
                self.combined = self.combined.rotate_left(1) ^ crc;
                self.block = None;
            }
            if self.done {
                return Ok(0);
            }
            self.done = !self.next_block()?;
        }
    }
}
