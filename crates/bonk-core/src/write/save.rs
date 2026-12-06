use std::fmt;
use std::io::{self, Write};
use std::time::Instant;

use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::{Control, Phase, Progress, chunk_for, hex, millis, progress_at, rate};
use crate::block::{BlockDevice, BlockError};

#[derive(Debug)]
pub enum SaveError {
    Device(BlockError),
    Output(io::Error),
    Cancelled,
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Device(err) => write!(f, "the drive could not be read: {err}"),
            Self::Output(err) => write!(f, "the image file could not be written: {err}"),
            Self::Cancelled => write!(f, "backup cancelled"),
        }
    }
}

impl std::error::Error for SaveError {}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SaveReport {
    pub bytes: u64,
    /// The system cache was dropped before the read. False: the read may have returned system memory and not the drive.
    pub cache_dropped: bool,
    /// SHA-256 of the bytes read from the drive, in hexadecimal.
    pub sha256: String,
    pub elapsed_ms: u64,
    pub bytes_per_second: f64,
}

/// Copies the whole drive to `out`, in order.
///
/// # Errors
/// A read of the drive or a write to `out` fails, or `progress` asks to stop.
pub fn save_device(
    dev: &mut dyn BlockDevice,
    out: &mut dyn Write,
    chunk: usize,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<SaveReport, SaveError> {
    let cache_dropped = dev.drop_cache().is_ok();
    let len = dev.size();
    let step = chunk_for(chunk, dev.block_size());
    let mut buf = vec![0u8; step];
    let mut hasher = Sha256::new();
    let started = Instant::now();
    let mut done = 0u64;
    while done < len {
        let n = usize::try_from((len - done).min(step as u64)).unwrap_or(step);
        dev.read_at(done, &mut buf[..n])
            .map_err(SaveError::Device)?;
        out.write_all(&buf[..n]).map_err(SaveError::Output)?;
        hasher.update(&buf[..n]);
        done += n as u64;
        if progress(&progress_at(Phase::Read, done, Some(len), started)) == Control::Cancel {
            return Err(SaveError::Cancelled);
        }
    }
    Ok(SaveReport {
        bytes: len,
        cache_dropped,
        sha256: hex(&hasher.finalize()),
        elapsed_ms: millis(started),
        bytes_per_second: rate(len, started),
    })
}
