// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![forbid(unsafe_code)]

mod download;
mod file_name;
pub mod icons;
pub mod link;
pub mod manifest;
pub mod search;
mod sums;

pub use download::{
    Advance, DownloadError, Hooks, RemoteFile, SILENCE_LIMIT, download, download_into, fetch_bytes,
    fetch_limited, fetch_text, is_url, is_validator_file,
};
pub use file_name::{download_name, file_name, is_plain_file_name};
pub use sums::{find_sha256, is_sha256};
