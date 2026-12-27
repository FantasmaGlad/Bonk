// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, BufRead};

use super::bits::Bits;
use super::invalid;

pub(super) const MAX_ALPHA: usize = 258;
pub(super) const MAX_CODE_LEN: u32 = 20;

pub(super) struct Table {
    size: usize,
    min_len: u32,
    limit: [i32; MAX_CODE_LEN as usize + 2],
    base: [i32; MAX_CODE_LEN as usize + 2],
    perm: [u16; MAX_ALPHA],
}

impl Table {
    pub(super) fn new(lengths: &[u8]) -> io::Result<Self> {
        let min_len = u32::from(lengths.iter().copied().min().unwrap_or(1));
        let max_len = u32::from(lengths.iter().copied().max().unwrap_or(1));
        let mut table = Self {
            size: lengths.len(),
            min_len,
            limit: [-1; MAX_CODE_LEN as usize + 2],
            base: [0; MAX_CODE_LEN as usize + 2],
            perm: [0; MAX_ALPHA],
        };
        let mut next = 0;
        for length in min_len..=max_len {
            for (symbol, _) in lengths
                .iter()
                .enumerate()
                .filter(|(_, l)| u32::from(**l) == length)
            {
                table.perm[next] = u16::try_from(symbol).map_err(|_| invalid("bad table"))?;
                next += 1;
            }
        }
        let mut count = [0i32; MAX_CODE_LEN as usize + 2];
        for length in lengths {
            count[usize::from(*length)] += 1;
        }
        let mut code = 0i32;
        let mut first_index = 0i32;
        for length in min_len..=max_len {
            let at = length as usize;
            table.base[at] = code - first_index;
            code += count[at];
            first_index += count[at];
            table.limit[at] = code - 1;
            code <<= 1;
        }
        Ok(table)
    }

    pub(super) fn decode<R: BufRead>(&self, bits: &mut Bits<R>) -> io::Result<u16> {
        let window = bits.peek(MAX_CODE_LEN)?;
        let mut length = self.min_len;
        loop {
            let code = i32::try_from(window >> (MAX_CODE_LEN - length))
                .map_err(|_| invalid("bad code"))?;
            if code <= self.limit[length as usize] {
                bits.skip(length);
                return usize::try_from(code - self.base[length as usize])
                    .ok()
                    .filter(|index| *index < self.size)
                    .and_then(|index| self.perm.get(index).copied())
                    .ok_or_else(|| invalid("Huffman code out of its table"));
            }
            length += 1;
            if length > MAX_CODE_LEN {
                return Err(invalid("Huffman code longer than 20 bits"));
            }
        }
    }
}
