// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Read};

use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest, Sha256, Sha512};

use crate::write::hex;

mod blocks;
mod md5;
mod sha1;

const CHUNK: usize = 1 << 20;

/// Hashes of one file, as publishers list them beside a download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Sums {
    pub size_bytes: u64,
    pub sha256: String,
    pub sha512: String,
    /// Forgeable: tells a damaged download, never a replaced one.
    pub sha1: String,
    /// Forgeable: tells a damaged download, never a replaced one.
    pub md5: String,
}

#[derive(Default)]
pub struct Digests {
    size: u64,
    sha256: Sha256,
    sha512: Sha512,
    sha1: sha1::Sha1,
    md5: md5::Md5,
}

impl Digests {
    pub fn update(&mut self, data: &[u8]) {
        self.size += data.len() as u64;
        self.sha256.update(data);
        self.sha512.update(data);
        self.sha1.update(data);
        self.md5.update(data);
    }

    #[must_use]
    pub fn finish(self) -> Sums {
        Sums {
            size_bytes: self.size,
            sha256: hex(&self.sha256.finalize()),
            sha512: hex(&self.sha512.finalize()),
            sha1: hex(&self.sha1.finish()),
            md5: hex(&self.md5.finish()),
        }
    }
}

pub fn sums(mut source: impl Read) -> io::Result<Sums> {
    let mut digests = Digests::default();
    let mut chunk = vec![0; CHUNK];
    loop {
        match source.read(&mut chunk) {
            Ok(0) => return Ok(digests.finish()),
            Ok(read) => digests.update(&chunk[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests;
