// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Write};

use bonk_core::read_at::read_range;

use crate::errors::Code;

use super::layout::open_read_only;
use super::{HEXDUMP_MAX, HexdumpArgs, Outcome};

pub(crate) fn hexdump(args: &HexdumpArgs, out: &mut dyn Write) -> io::Result<Outcome> {
    if args.len == 0 || args.len > HEXDUMP_MAX {
        return Ok(Outcome::Failed(
            Code::InvalidArgument,
            format!("invalid length: {} (1 to {HEXDUMP_MAX} bytes)", args.len),
        ));
    }
    let device = match open_read_only(&args.image, args.trace_io) {
        Ok(device) => device,
        Err((code, message)) => return Ok(Outcome::Failed(code, message)),
    };
    let size = device.size();
    if args.offset >= size {
        return Ok(Outcome::Failed(
            Code::InvalidArgument,
            format!(
                "offset {} past the end of the image ({size} bytes)",
                args.offset
            ),
        ));
    }
    let len = args.len.min(size - args.offset);
    let bytes = match read_range(&*device, args.offset, len) {
        Ok(bytes) => bytes,
        Err(error) => {
            return Ok(Outcome::Failed(
                Code::SourceUnreadable,
                format!("could not read: {error}"),
            ));
        }
    };
    for line in hexdump_lines(args.offset, &bytes) {
        writeln!(out, "{line}")?;
    }
    if len < args.len {
        writeln!(
            out,
            "(end of image: {len} bytes read of {} requested)",
            args.len
        )?;
    }
    Ok(Outcome::Done)
}

pub(crate) fn hexdump_lines(start: u64, bytes: &[u8]) -> Vec<String> {
    bytes
        .chunks(16)
        .enumerate()
        .map(|(row, chunk)| {
            let offset = start + (row as u64) * 16;
            let mut hex = String::new();
            for i in 0..16 {
                if i == 8 {
                    hex.push(' ');
                }
                match chunk.get(i) {
                    Some(b) => hex.push_str(&format!("{b:02x} ")),
                    None => hex.push_str("   "),
                }
            }
            let ascii: String = chunk
                .iter()
                .map(|b| {
                    if b.is_ascii_graphic() || *b == b' ' {
                        *b as char
                    } else {
                        '.'
                    }
                })
                .collect();
            format!("{offset:08x}  {hex} |{ascii}|")
        })
        .collect()
}
