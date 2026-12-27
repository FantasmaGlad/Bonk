// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io;

use super::invalid;

const RUN_BEFORE_COUNT: u32 = 4;

const CRC_TABLE: [u32; 256] = crc_table();

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = (index as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

pub(super) struct Output {
    tt: Vec<u32>,
    position: u32,
    left: usize,
    expected_crc: u32,
    crc: u32,
    last: u8,
    same: u32,
    repeat: u32,
}

impl Output {
    pub(super) fn new(mut tt: Vec<u32>, counts: &[usize; 256], origin: usize, crc: u32) -> Self {
        let mut next = [0usize; 256];
        let mut sum = 0;
        for (slot, count) in next.iter_mut().zip(counts) {
            *slot = sum;
            sum += count;
        }
        for index in 0..tt.len() {
            let byte = (tt[index] & 0xFF) as usize;
            tt[next[byte]] |= (index as u32) << 8;
            next[byte] += 1;
        }
        let position = tt[origin] >> 8;
        let left = tt.len();
        Self {
            tt,
            position,
            left,
            expected_crc: crc,
            crc: !0,
            last: 0,
            same: 0,
            repeat: 0,
        }
    }

    fn next_byte(&mut self) -> u8 {
        self.position = self.tt[self.position as usize];
        let byte = (self.position & 0xFF) as u8;
        self.position >>= 8;
        self.left -= 1;
        byte
    }

    pub(super) fn fill(&mut self, out: &mut [u8]) -> usize {
        let mut written = 0;
        while written < out.len() {
            if self.repeat > 0 {
                out[written] = self.last;
                self.repeat -= 1;
                written += 1;
                continue;
            }
            if self.left == 0 {
                break;
            }
            let byte = self.next_byte();
            if self.same == RUN_BEFORE_COUNT {
                self.repeat = u32::from(byte);
                self.same = 0;
                continue;
            }
            self.same = if self.same > 0 && byte == self.last {
                self.same + 1
            } else {
                1
            };
            self.last = byte;
            out[written] = byte;
            written += 1;
        }
        for byte in &out[..written] {
            self.crc = (self.crc << 8) ^ CRC_TABLE[((self.crc >> 24) as u8 ^ byte) as usize];
        }
        written
    }

    pub(super) fn finish(&self) -> io::Result<u32> {
        if self.left > 0 || self.repeat > 0 {
            return Err(invalid("block left unread"));
        }
        let crc = !self.crc;
        if crc == self.expected_crc {
            Ok(crc)
        } else {
            Err(invalid("block CRC does not match its data"))
        }
    }
}
