// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bonk_core::write::{Control, Progress, VerifyError, hash_stream};
use bonk_ops::errors::Code;
use bonk_ops::job::{self, Deps, JobError};
use clap::Args;
use schemars::JsonSchema;
use serde::Serialize;

use crate::notices::Opener;
use crate::transfer::{self, ProgressMode};
use bonk_hal::notify::Step;

const HASH_CHUNK: usize = 4 << 20;

#[derive(Debug, Args)]
pub(crate) struct DownloadArgs {
    /// Image identifier (see `bonk catalog list`)
    #[arg(value_name = "ID")]
    id: String,
    /// Catalog address (`BONK_CATALOG_URL`); its signature is checked wherever it comes from
    #[arg(long, value_name = "URL")]
    catalog_url: Option<String>,
    /// Download directory; by default the user's cache directory
    #[arg(long, value_name = "DIR")]
    cache_dir: Option<PathBuf>,
    /// How progress is shown
    #[arg(long, value_enum, default_value_t = ProgressMode::Auto)]
    progress: ProgressMode,
    /// Result as JSON
    #[arg(long)]
    json: bool,
    /// Show each step and the end in the system's notifications (Linux, Windows)
    #[arg(long)]
    notify: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Downloaded {
    id: String,
    pub(crate) path: String,
    pub(crate) sha256: String,
    bytes: u64,
    /// Kept by an earlier download: checked again, nothing fetched.
    already_kept: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct DownloadDone {
    schema_version: u32,
    event: &'static str,
    download: Downloaded,
}

pub(crate) fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(DownloadDone)).unwrap_or_default()
}

pub(crate) fn run(
    args: &DownloadArgs,
    access: &super::Access,
    notices: &Opener,
    deps: &Deps<'_>,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let mode = transfer::progress_mode(args.progress, quiet);
    let result = {
        let mut sink = transfer::sink(mode, &mut *out, &mut *err);
        notices.open(args.notify).watch(
            &mut sink,
            |progress| download(args, access, deps, progress),
            |kept| {
                Some(Step::Downloaded {
                    path: kept.path.clone(),
                })
            },
        )
    };
    transfer::end_progress_line(mode, err);
    let result = result.map(|download| DownloadDone {
        schema_version: job::SCHEMA_VERSION,
        event: "result",
        download,
    });
    transfer::print_outcome(result, mode, args.json, out, err, |done, out| {
        writeln!(out, "{}", done.download.path)
    })
}

fn download(
    args: &DownloadArgs,
    access: &super::Access,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<Downloaded, JobError> {
    let request = Request {
        id: &args.id,
        catalog_url: args.catalog_url.as_deref(),
        cache_dir: args.cache_dir.as_deref(),
        destination: super::Destination::Cache,
    };
    let source = request.source(access)?;
    bonk_hal::interrupt::install();
    fetch_found(request.id, source, request.cache_dir, deps, progress)
}

pub(crate) struct Request<'a> {
    pub(crate) id: &'a str,
    pub(crate) catalog_url: Option<&'a str>,
    pub(crate) cache_dir: Option<&'a Path>,
    pub(crate) destination: super::Destination,
}

impl Request<'_> {
    fn source(&self, access: &super::Access) -> Result<super::CatalogSource, JobError> {
        let (loaded, _, _) = super::load_from(access, self.catalog_url, self.cache_dir)?;
        super::resolve_image(&loaded.catalog, self.id, self.destination)
    }
}

pub(crate) fn fetch_checked(
    request: &Request<'_>,
    access: &super::Access,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<Downloaded, JobError> {
    let source = request.source(access)?;
    fetch_found(request.id, source, request.cache_dir, deps, progress)
}

pub(crate) fn fetch_found(
    id: &str,
    source: super::CatalogSource,
    cache_dir: Option<&Path>,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<Downloaded, JobError> {
    let url = source.url.to_string_lossy();
    let sha256 = source.sha256;
    let named = crate::fetch::Named {
        url: &url,
        file_name: source.file_name.as_deref(),
        size_bytes: Some(source.size_bytes),
    };
    let (dest, already_kept) =
        crate::fetch::kept_or_fetched(named, cache_dir, &sha256, deps, progress)?;
    let mut heard = |update: &Progress| {
        if progress(update) == Control::Cancel || (deps.io.cancelled)() {
            Control::Cancel
        } else {
            Control::Continue
        }
    };
    let bytes = check(&dest, &sha256, &mut heard)?;
    Ok(Downloaded {
        id: id.to_owned(),
        path: dest.display().to_string(),
        sha256,
        bytes,
        already_kept,
    })
}

fn check(
    path: &Path,
    expected: &str,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<u64, JobError> {
    let unreadable = |failure: io::Error| JobError {
        code: Code::SourceUnreadable,
        message: format!("{}: {failure}", path.display()),
    };
    let mut file = File::open(path).map_err(unreadable)?;
    let size = file.metadata().map_err(unreadable)?.len();
    let actual =
        hash_stream(&mut file, Some(size), HASH_CHUNK, progress).map_err(|failure| JobError {
            code: match failure {
                VerifyError::Cancelled => Code::Cancelled,
                _ => Code::SourceUnreadable,
            },
            message: failure.to_string(),
        })?;
    if actual.eq_ignore_ascii_case(expected) {
        return Ok(size);
    }
    if let Err(failure) = fs::remove_file(path) {
        log::warn!(target: "bonk::catalog", error = failure.to_string().as_str(); "corrupt download not removed");
    }
    Err(JobError {
        code: Code::SourceHashMismatch,
        message: format!(
            "{}: SHA-256 {actual}, the catalog gives {expected}; the file was removed",
            path.display()
        ),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn kept(name: &str, content: &[u8]) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("bonk-download-{}-{name}", std::process::id()));
        fs::write(&path, content).expect("image written");
        path
    }

    #[test]
    fn matching_image_is_kept_with_its_size() {
        let path = kept("ok", b"abc");
        let size = check(&path, ABC_SHA256, &mut |_| Control::Continue).expect("right hash");
        assert_eq!(size, 3);
        assert!(path.exists());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn altered_image_is_refused_and_removed() {
        let path = kept("altered", b"abd");
        let error = check(&path, ABC_SHA256, &mut |_| Control::Continue).expect_err("refused");
        assert_eq!(error.code, Code::SourceHashMismatch);
        assert!(!path.exists());
    }
}
