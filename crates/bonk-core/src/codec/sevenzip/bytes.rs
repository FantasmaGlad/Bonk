// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io;

use crate::codec::CodecError;

pub(super) const END: u8 = 0x00;

pub(super) fn invalid(what: &str) -> CodecError {
    CodecError::Io(io::Error::new(
        io::ErrorKind::InvalidData,
        format!("7z: {what}"),
    ))
}

pub(super) fn once<T>(slot: &mut Option<T>, value: T) -> Result<(), CodecError> {
    match slot.replace(value) {
        None => Ok(()),
        Some(_) => Err(invalid("property given twice")),
    }
}

pub(super) struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    pub(super) fn byte(&mut self) -> Result<u8, CodecError> {
        let byte = *self
            .data
            .get(self.at)
            .ok_or_else(|| invalid("header ends too soon"))?;
        self.at += 1;
        Ok(byte)
    }

    pub(super) fn take(&mut self, len: u64) -> Result<&'a [u8], CodecError> {
        let len = usize::try_from(len)
            .ok()
            .filter(|len| *len <= self.data.len() - self.at)
            .ok_or_else(|| invalid("header ends too soon"))?;
        let taken = &self.data[self.at..self.at + len];
        self.at += len;
        Ok(taken)
    }

    pub(super) fn u32(&mut self) -> Result<u32, CodecError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub(super) fn number(&mut self) -> Result<u64, CodecError> {
        let first = self.byte()?;
        let mut value = 0u64;
        for index in 0..8 {
            let mask = 0x80u8 >> index;
            if first & mask == 0 {
                return Ok(value | u64::from(first & (mask - 1)) << (8 * index));
            }
            value |= u64::from(self.byte()?) << (8 * index);
        }
        Ok(value)
    }

    pub(super) fn count(&mut self, limit: u64) -> Result<usize, CodecError> {
        let count = self.number()?;
        usize::try_from(count)
            .ok()
            .filter(|_| count <= limit)
            .ok_or_else(|| invalid("more items than Bonk reads"))
    }

    pub(super) fn bits(&mut self, count: usize) -> Result<Vec<bool>, CodecError> {
        let bytes = self.take(count.div_ceil(8) as u64)?;
        Ok((0..count)
            .map(|at| bytes[at / 8] & (0x80 >> (at % 8)) != 0)
            .collect())
    }

    pub(super) fn defined(&mut self, count: usize) -> Result<Vec<bool>, CodecError> {
        if self.byte()? == 0 {
            self.bits(count)
        } else {
            Ok(vec![true; count])
        }
    }

    pub(super) fn digests(&mut self, count: usize) -> Result<Vec<Option<u32>>, CodecError> {
        self.defined(count)?
            .into_iter()
            .map(|defined| defined.then(|| self.u32()).transpose())
            .collect()
    }
}
