// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Read};
use std::sync::Arc;

use crate::read_at::ReadAt;

pub type Positional = Arc<dyn ReadAt + Send + Sync>;

pub(super) struct Window {
    source: Positional,
    position: u64,
    end: u64,
}

impl Window {
    pub(super) fn new(source: Positional, position: u64, end: u64) -> Self {
        Self {
            source,
            position,
            end,
        }
    }
}

impl Read for Window {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.end - self.position;
        let n = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        self.source.read_exact_at(self.position, &mut buf[..n])?;
        self.position += n as u64;
        Ok(n)
    }
}
