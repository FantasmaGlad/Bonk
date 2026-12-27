// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Read};
use std::time::Instant;

use bonk_core::write::{self as engine, Control, Progress};
use bonk_optical::{BLOCK, Burner, OpticalError, Phase};

use crate::errors::Code;
use crate::job::types::{JobError, fail};

pub(super) const READ_BLOCKS: u32 = 32;

pub(super) fn refused(error: OpticalError, fallback: Code) -> JobError {
    let code = match &error {
        OpticalError::Unsupported => Code::EnumerationUnsupported,
        OpticalError::Enumerate(e) => Code::of_enumeration(e),
        OpticalError::Open { source, .. } if source.kind() == io::ErrorKind::PermissionDenied => {
            Code::DeviceOpenDenied
        }
        OpticalError::Busy(_) => Code::UnmountFailed,
        OpticalError::NoDisc
        | OpticalError::Profile(_)
        | OpticalError::NotBlank
        | OpticalError::NeedsErase
        | OpticalError::TestProfile(_)
        | OpticalError::TestIgnored => Code::DiscRefused,
        OpticalError::Options(_) => Code::InvalidArgument,
        OpticalError::TooSmall { .. } => Code::SourceTooLarge,
        OpticalError::Image(_) => Code::SourceUnreadable,
        OpticalError::Open { .. } | OpticalError::Command { .. } | OpticalError::Reply(_) => {
            fallback
        }
    };
    fail(code, error)
}

pub(super) fn shown<'a>(
    total: u64,
    erase: bool,
    progress: &'a mut dyn FnMut(&Progress) -> Control,
) -> impl FnMut(Phase) + 'a {
    let started = Instant::now();
    move |phase| {
        let elapsed = started.elapsed();
        let share = |fraction: Option<u16>| match fraction {
            Some(fraction) => ((total * u64::from(fraction)) >> 16, Some(total)),
            None => (0, None),
        };
        let (phase, (done, of), rate) = match phase {
            Phase::Preparing if erase => (engine::Phase::Erase, share(None), 0.0),
            Phase::Preparing => (engine::Phase::Write, (0, Some(total)), 0.0),
            Phase::Erasing { progress } => (engine::Phase::Erase, share(progress), 0.0),
            Phase::Writing { done, .. } => (
                engine::Phase::Write,
                (done, Some(total)),
                done as f64 / elapsed.as_secs_f64().max(0.001),
            ),
            Phase::Closing { progress } => (engine::Phase::Close, share(progress), 0.0),
        };
        progress(&Progress {
            phase,
            bytes_done: done,
            bytes_total: of,
            bytes_per_second: rate,
            elapsed_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            copy: None,
        });
    }
}

pub(super) struct DiscReader<'a> {
    burner: &'a mut Burner,
    lba: u32,
    left: u64,
    buffer: Vec<u8>,
    at: usize,
    filled: usize,
}

impl<'a> DiscReader<'a> {
    pub(super) fn new(burner: &'a mut Burner, lba: u32, bytes: u64) -> Self {
        Self {
            burner,
            lba,
            left: bytes,
            buffer: vec![0; READ_BLOCKS as usize * BLOCK],
            at: 0,
            filled: 0,
        }
    }

    fn refill(&mut self) -> io::Result<()> {
        let blocks = self.left.div_ceil(BLOCK as u64).min(u64::from(READ_BLOCKS));
        let length = blocks as usize * BLOCK;
        self.burner
            .read(self.lba, &mut self.buffer[..length])
            .map_err(io::Error::other)?;
        self.lba += blocks as u32;
        self.filled = usize::try_from(self.left).map_or(length, |left| left.min(length));
        self.left -= self.filled as u64;
        self.at = 0;
        Ok(())
    }
}

impl Read for DiscReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at == self.filled {
            if self.left == 0 {
                return Ok(0);
            }
            self.refill()?;
        }
        let n = buf.len().min(self.filled - self.at);
        buf[..n].copy_from_slice(&self.buffer[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}
