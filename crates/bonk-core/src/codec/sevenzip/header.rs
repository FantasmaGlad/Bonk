// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::bytes::{Bytes, END, invalid, once};
use super::streams::{self, MAX_ITEMS, Streams};
use crate::codec::CodecError;

pub(super) const HEADER: u8 = 0x01;
pub(super) const ENCODED_HEADER: u8 = 0x17;
const ARCHIVE_PROPERTIES: u8 = 0x02;
const MAIN_STREAMS: u8 = 0x04;
const FILES: u8 = 0x05;
const EMPTY_STREAM: u8 = 0x0E;
const EMPTY_FILE: u8 = 0x0F;
const NAME: u8 = 0x11;

pub(super) struct File {
    pub(super) name: String,
    pub(super) stream: bool,
    pub(super) directory: bool,
}

pub(super) struct Archive {
    pub(super) streams: Streams,
    pub(super) files: Vec<File>,
}

fn names(bytes: &mut Bytes<'_>, count: usize) -> Result<Vec<String>, CodecError> {
    if bytes.byte()? != 0 {
        return Err(invalid("names stored outside the header"));
    }
    (0..count)
        .map(|_| {
            let mut units = Vec::new();
            loop {
                let pair = bytes.take(2)?;
                match u16::from_le_bytes([pair[0], pair[1]]) {
                    0 => break,
                    unit => units.push(unit),
                }
            }
            String::from_utf16(&units).map_err(|_| invalid("file name is not UTF-16"))
        })
        .collect()
}

fn files(bytes: &mut Bytes<'_>) -> Result<Vec<File>, CodecError> {
    let count = bytes.count(MAX_ITEMS)?;
    let mut empty_stream: Option<Vec<bool>> = None;
    let mut empty_file = None;
    let mut found = None;
    loop {
        let id = bytes.byte()?;
        if id == END {
            break;
        }
        let len = bytes.number()?;
        let mut part = Bytes::new(bytes.take(len)?);
        match id {
            EMPTY_STREAM => once(&mut empty_stream, part.bits(count)?)?,
            EMPTY_FILE => {
                let empties = empty_stream.iter().flatten().filter(|empty| **empty);
                once(&mut empty_file, part.bits(empties.count())?)?;
            }
            NAME => once(&mut found, names(&mut part, count)?)?,
            _ => {}
        }
    }
    let names = found.ok_or_else(|| invalid("files without names"))?;
    let empty_stream = empty_stream.unwrap_or_else(|| vec![false; count]);
    let empty_file = empty_file.unwrap_or_default();
    let mut empties = 0;
    Ok(names
        .into_iter()
        .zip(empty_stream)
        .map(|(name, empty)| {
            let directory = empty && !empty_file.get(empties).copied().unwrap_or(false);
            empties += usize::from(empty);
            File {
                name,
                stream: !empty,
                directory,
            }
        })
        .collect())
}

pub(super) fn header(bytes: &mut Bytes<'_>) -> Result<Archive, CodecError> {
    let mut id = bytes.byte()?;
    if id == ARCHIVE_PROPERTIES {
        while bytes.byte()? != END {
            let len = bytes.number()?;
            bytes.take(len)?;
        }
        id = bytes.byte()?;
    }
    let mut streams = Streams::default();
    if id == MAIN_STREAMS {
        streams = streams::streams(bytes)?;
        id = bytes.byte()?;
    }
    let mut files = Vec::new();
    if id == FILES {
        files = self::files(bytes)?;
        id = bytes.byte()?;
    }
    if id == END {
        Ok(Archive { streams, files })
    } else {
        Err(invalid("unknown property in the header"))
    }
}
