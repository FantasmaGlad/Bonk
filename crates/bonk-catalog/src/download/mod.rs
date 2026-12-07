use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::Duration;

mod http;
mod partial;
mod remote;
mod stream;
mod transfer;

use http::*;
pub use http::{fetch_bytes, fetch_limited, fetch_text, is_url};
pub use partial::is_validator_file;
use partial::*;
pub use remote::RemoteFile;
use transfer::fill;

const CHUNK: usize = 256 * 1024;
/// Chunks queued between the two threads: bounds memory when the disk is slower than the network.
const QUEUED_CHUNKS: usize = 8;
pub const SILENCE_LIMIT: Duration = Duration::from_secs(60);
/// A checksum file fits well within this; the cap guards against a wrong URL.
const TEXT_LIMIT: u64 = 1 << 20;

#[derive(Debug)]
pub enum DownloadError {
    Scheme(String),
    Refused { url: String, status: u16 },
    Network(String),
    Inconsistent(String),
    Io(io::Error),
    Cancelled,
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scheme(url) => write!(
                f,
                "{url}: only https:// is accepted (http:// only to this machine)"
            ),
            Self::Refused { url, status } => write!(f, "{url}: the server answers {status}"),
            Self::Network(message) | Self::Inconsistent(message) => f.write_str(message),
            Self::Io(err) => write!(f, "download file: {err}"),
            Self::Cancelled => f.write_str("download cancelled, can be resumed"),
        }
    }
}

impl std::error::Error for DownloadError {}

impl DownloadError {
    /// A rolling distribution deletes yesterday's snapshot as it publishes today's: the signed catalog only
    /// names the new file at its next publication.
    #[must_use]
    pub fn of_catalog_image(&self) -> String {
        match self {
            Self::Refused {
                status: 404 | 410, ..
            } => format!(
                "{self}: the publisher replaced or removed this file; the catalog takes its new address at its next publication, try again later"
            ),
            _ => self.to_string(),
        }
    }
}

impl From<bonk_net::Blocked> for DownloadError {
    fn from(blocked: bonk_net::Blocked) -> Self {
        Self::Network(blocked.to_string())
    }
}

impl From<io::Error> for DownloadError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Advance {
    pub done: u64,
    pub total: Option<u64>,
}

pub struct Hooks<'a> {
    pub progress: &'a mut dyn FnMut(Advance),
    pub cancelled: &'a dyn Fn() -> bool,
    pub pause: &'a dyn Fn(u32),
    pub silence_limit: Duration,
    /// Size the file may not exceed, when a trusted source gives it: a server cannot fill the disk.
    pub size_limit: Option<u64>,
}

/// Resumes `<dest>.part` if present. Retries alone while the network gives new bytes; after a final cut the
/// partial file stays for next time.
///
/// # Errors
/// Refused address or response, network after every attempt, local write, or cancel.
pub fn download(url: &str, dest: &Path, hooks: &mut Hooks<'_>) -> Result<u64, DownloadError> {
    let agent = bonk_net::agent(https_required(url)?)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = with_suffix(dest, ".part");
    let mut partial = Partial::open(&part)?;
    fill(&agent, url, &mut partial, hooks)?;
    let done = partial.done;
    partial.finish(&part, dest)?;
    Ok(done)
}

/// [`download`] into a file the caller opened for reading and writing, such as one a phone's shared storage
/// hands over: resumed from its length, never renamed.
///
/// # Errors
/// As [`download`].
pub fn download_into(url: &str, file: File, hooks: &mut Hooks<'_>) -> Result<u64, DownloadError> {
    let agent = bonk_net::agent(https_required(url)?)?;
    let mut partial = Partial::adopt(file)?;
    fill(&agent, url, &mut partial, hooks)?;
    partial.file.sync_all()?;
    Ok(partial.done)
}
