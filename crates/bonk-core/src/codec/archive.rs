// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Read};

use super::{CodecError, Format};

const IMAGE_SUFFIXES: [&str; 8] = [
    ".img", ".iso", ".raw", ".bin", ".dd", ".wic", ".usb", ".hddimg",
];
const LISTED: usize = 12;

fn is_image_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    IMAGE_SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
}

fn listed(names: &[&str]) -> String {
    let mut shown: Vec<&str> = names.iter().copied().take(LISTED).collect();
    if names.len() > LISTED {
        shown.push("...");
    }
    shown.join(", ")
}

pub(super) fn choose<'a, T>(
    files: &'a [T],
    name: impl Fn(&T) -> &str,
    wanted: Option<&str>,
) -> Result<&'a T, CodecError> {
    let names: Vec<&str> = files.iter().map(&name).collect();
    if let Some(wanted) = wanted {
        return names
            .iter()
            .position(|name| *name == wanted)
            .map(|at| &files[at])
            .ok_or_else(|| {
                CodecError::Archive(format!(
                    "no file named {wanted} in the archive; it holds: {}",
                    listed(&names)
                ))
            });
    }
    let images: Vec<usize> = (0..names.len())
        .filter(|&at| is_image_name(names[at]))
        .collect();
    match (files, images.as_slice()) {
        ([only], _) => Ok(only),
        (_, [only]) => Ok(&files[*only]),
        ([], _) => Err(CodecError::Archive("the archive holds no file".to_owned())),
        _ => Err(CodecError::Archive(format!(
            "the archive holds several files, name the image among {}",
            listed(&names)
        ))),
    }
}

pub(super) struct Checked<R> {
    inner: R,
    format: Format,
    crc: flate2::Crc,
    left: u64,
    expected: Option<u32>,
}

impl<R: Read> Checked<R> {
    pub(super) fn new(inner: R, format: Format, size: u64, expected: Option<u32>) -> Self {
        Self {
            inner,
            format,
            crc: flate2::Crc::new(),
            left: size,
            expected,
        }
    }

    fn wrong(&self, what: &str) -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: {what}", self.format),
        )
    }
}

impl<R: Read> Read for Checked<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = self.inner.read(buf)?;
        if n as u64 > self.left {
            return Err(self.wrong("entry longer than its directory says"));
        }
        if n == 0 && self.left > 0 {
            return Err(self.wrong("entry shorter than its directory says"));
        }
        self.crc.update(&buf[..n]);
        self.left -= n as u64;
        let wrong_crc = self.expected.is_some_and(|crc| crc != self.crc.sum());
        if n > 0 && self.left == 0 && wrong_crc {
            return Err(self.wrong("wrong CRC-32"));
        }
        Ok(n)
    }
}
