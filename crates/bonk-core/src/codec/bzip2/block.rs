// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, BufRead};

use super::bits::Bits;
use super::huffman::{MAX_ALPHA, MAX_CODE_LEN, Table};
use super::invalid;
use super::output::Output;

const MIN_GROUPS: u32 = 2;
const MAX_GROUPS: u32 = 6;
const GROUP_SIZE: u32 = 50;
const MAX_SELECTORS: usize = 18002;
const RUNA: u16 = 0;
const RUNB: u16 = 1;

struct Coding {
    symbols: Vec<u8>,
    selectors: Vec<u8>,
    tables: Vec<Table>,
}

pub(super) fn read<R: BufRead>(bits: &mut Bits<R>, max_len: usize) -> io::Result<Output> {
    let crc = bits.read(32)?;
    if bits.bit()? {
        return Err(invalid(
            "randomised block, written by bzip2 0.9.0 or earlier: not supported",
        ));
    }
    let origin = bits.read(24)? as usize;
    let coding = coding(bits)?;
    let (tt, counts) = symbols(bits, &coding, max_len)?;
    if origin >= tt.len() {
        return Err(invalid("origin pointer outside the block"));
    }
    Ok(Output::new(tt, &counts, origin, crc))
}

fn coding<R: BufRead>(bits: &mut Bits<R>) -> io::Result<Coding> {
    let symbols = symbols_in_use(bits)?;
    let groups = bits.read(3)?;
    if !(MIN_GROUPS..=MAX_GROUPS).contains(&groups) {
        return Err(invalid("number of Huffman tables out of range"));
    }
    let selectors = selectors(bits, groups)?;
    let tables = (0..groups)
        .map(|_| code_lengths(bits, symbols.len() + 2).and_then(|lengths| Table::new(&lengths)))
        .collect::<io::Result<Vec<_>>>()?;
    Ok(Coding {
        symbols,
        selectors,
        tables,
    })
}

fn symbols_in_use<R: BufRead>(bits: &mut Bits<R>) -> io::Result<Vec<u8>> {
    let rows = bits.read(16)?;
    let mut symbols = Vec::new();
    for row in (0..16u8).filter(|row| rows & (0x8000 >> row) != 0) {
        let columns = bits.read(16)?;
        for column in (0..16u8).filter(|column| columns & (0x8000 >> column) != 0) {
            symbols.push(row * 16 + column);
        }
    }
    if symbols.is_empty() {
        return Err(invalid("block uses no byte value"));
    }
    Ok(symbols)
}

fn selectors<R: BufRead>(bits: &mut Bits<R>, groups: u32) -> io::Result<Vec<u8>> {
    let count = bits.read(15)? as usize;
    if count == 0 {
        return Err(invalid("block has no selector"));
    }
    let mut order: Vec<u8> = (0..groups as u8).collect();
    let mut selectors = Vec::with_capacity(count.min(MAX_SELECTORS));
    for index in 0..count {
        let mut rank = 0;
        while bits.bit()? {
            rank += 1;
            if rank >= groups as usize {
                return Err(invalid("selector out of range"));
            }
        }
        if index < MAX_SELECTORS {
            order[..=rank].rotate_right(1);
            selectors.push(order[0]);
        }
    }
    Ok(selectors)
}

fn code_lengths<R: BufRead>(bits: &mut Bits<R>, alpha: usize) -> io::Result<Vec<u8>> {
    let mut length = bits.read(5)?;
    let mut lengths = Vec::with_capacity(alpha);
    for _ in 0..alpha {
        loop {
            if !(1..=MAX_CODE_LEN).contains(&length) {
                return Err(invalid("Huffman code length out of range"));
            }
            if !bits.bit()? {
                break;
            }
            if bits.bit()? {
                length -= 1;
            } else {
                length += 1;
            }
        }
        lengths.push(length as u8);
    }
    debug_assert!(lengths.len() <= MAX_ALPHA);
    Ok(lengths)
}

struct Decoder<'a, R> {
    bits: &'a mut Bits<R>,
    coding: &'a Coding,
    selector: usize,
    left: u32,
}

impl<R: BufRead> Decoder<'_, R> {
    fn next(&mut self) -> io::Result<u16> {
        if self.left == 0 {
            self.selector += 1;
            self.left = GROUP_SIZE;
        }
        self.left -= 1;
        let table = self
            .coding
            .selectors
            .get(self.selector - 1)
            .and_then(|selector| self.coding.tables.get(usize::from(*selector)))
            .ok_or_else(|| invalid("more symbols than selectors"))?;
        table.decode(self.bits)
    }
}

fn symbols<R: BufRead>(
    bits: &mut Bits<R>,
    coding: &Coding,
    max_len: usize,
) -> io::Result<(Vec<u32>, [usize; 256])> {
    let end = coding.symbols.len() as u16 + 1;
    let mut decoder = Decoder {
        bits,
        coding,
        selector: 0,
        left: 0,
    };
    let mut order: Vec<u8> = (0..=255).collect();
    let mut tt = Vec::with_capacity(max_len);
    let mut counts = [0usize; 256];
    let mut symbol = decoder.next()?;
    while symbol != end {
        if symbol <= RUNB {
            let (run, next) = run(&mut decoder, symbol, max_len)?;
            let byte = coding.symbols[usize::from(order[0])];
            push(&mut tt, &mut counts, byte, run, max_len)?;
            symbol = next;
            continue;
        }
        let rank = usize::from(symbol - 1);
        let value = order[rank];
        order.copy_within(..rank, 1);
        order[0] = value;
        let byte = *coding
            .symbols
            .get(usize::from(value))
            .ok_or_else(|| invalid("symbol out of range"))?;
        push(&mut tt, &mut counts, byte, 1, max_len)?;
        symbol = decoder.next()?;
    }
    Ok((tt, counts))
}

fn run<R: BufRead>(
    decoder: &mut Decoder<'_, R>,
    mut symbol: u16,
    max_len: usize,
) -> io::Result<(usize, u16)> {
    let mut run = 0usize;
    let mut weight = 1usize;
    while symbol == RUNA || symbol == RUNB {
        run += weight << symbol;
        weight <<= 1;
        if run > max_len {
            return Err(invalid("run longer than the block"));
        }
        symbol = decoder.next()?;
    }
    Ok((run, symbol))
}

fn push(
    tt: &mut Vec<u32>,
    counts: &mut [usize; 256],
    byte: u8,
    run: usize,
    max_len: usize,
) -> io::Result<()> {
    if tt.len() + run > max_len {
        return Err(invalid("block longer than its declared size"));
    }
    counts[usize::from(byte)] += run;
    tt.resize(tt.len() + run, u32::from(byte));
    Ok(())
}
