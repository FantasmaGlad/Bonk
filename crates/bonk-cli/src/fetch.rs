use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use bonk_catalog::{Advance, DownloadError, Hooks, SILENCE_LIMIT};
use bonk_core::write::{Control, Phase, Progress};
use bonk_ops::errors::Code;
use bonk_ops::job::{self, Deps, JobError, WriteJob, WriteOutcome};

/// Short pauses per attempt before retrying a download: about 2 s more each time, for the network to come
/// back.
const RETRY_PAUSES: u32 = 8;

pub(crate) struct Request<'a> {
    pub(crate) source: &'a Path,
    pub(crate) sha256_file: Option<&'a str>,
    pub(crate) cache_dir: Option<&'a Path>,
    pub(crate) file_name: Option<&'a str>,
    pub(crate) size_bytes: Option<u64>,
}

#[derive(Debug, Default)]
pub(crate) struct Fetch {
    pub(crate) sha256_file: Option<String>,
    pub(crate) cache_dir: Option<PathBuf>,
    pub(crate) file_name: Option<String>,
    pub(crate) size_bytes: Option<u64>,
}

impl Fetch {
    pub(crate) fn request<'a>(&'a self, source: &'a Path) -> Request<'a> {
        Request {
            source,
            sha256_file: self.sha256_file.as_deref(),
            cache_dir: self.cache_dir.as_deref(),
            file_name: self.file_name.as_deref(),
            size_bytes: self.size_bytes,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Named<'a> {
    pub(crate) url: &'a str,
    pub(crate) file_name: Option<&'a str>,
    /// Given by the signed catalog only.
    pub(crate) size_bytes: Option<u64>,
}

/// A cache file to forget if it proves wrong: downloading it again is the only remedy.
#[derive(Debug)]
struct Downloaded(PathBuf);

impl Downloaded {
    fn forget_if_corrupt(&self, error: &JobError) {
        if error.code == Code::SourceHashMismatch
            && let Err(failure) = fs::remove_file(&self.0)
        {
            log::warn!(target: "bonk::catalog", error = failure.to_string().as_str(); "corrupt download not removed");
        }
    }
}

fn error(code: Code, message: impl std::fmt::Display) -> JobError {
    JobError {
        code,
        message: message.to_string(),
    }
}

pub(crate) fn download_error(failure: &DownloadError) -> JobError {
    let code = match failure {
        DownloadError::Cancelled => Code::Cancelled,
        _ => Code::DownloadFailed,
    };
    error(code, failure)
}

pub(crate) fn catalog_download_error(failure: &DownloadError) -> JobError {
    JobError {
        message: failure.of_catalog_image(),
        ..download_error(failure)
    }
}

fn sha256_from_file(location: &str, name: &str) -> Result<String, JobError> {
    let text = if bonk_catalog::is_url(location) {
        bonk_catalog::fetch_text(location).map_err(|failure| download_error(&failure))?
    } else {
        fs::read_to_string(location)
            .map_err(|failure| error(Code::SourceUnreadable, format!("{location}: {failure}")))?
    };
    bonk_catalog::find_sha256(&text, name).ok_or_else(|| {
        error(
            Code::InvalidArgument,
            format!("{location} gives no SHA-256 hash for {name}"),
        )
    })
}

pub(crate) fn write(
    request: &Request<'_>,
    job: &mut WriteJob,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<WriteOutcome, JobError> {
    let downloaded = resolve(request, job, deps, progress)?;
    let result = job::write(job, deps, progress);
    if let (Some(downloaded), Err(error)) = (&downloaded, &result) {
        downloaded.forget_if_corrupt(error);
    }
    result
}

/// Everything that would refuse the write is checked before downloading.
fn resolve(
    request: &Request<'_>,
    job: &mut WriteJob,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<Option<Downloaded>, JobError> {
    let source = request.source.to_str().filter(|s| bonk_catalog::is_url(s));
    let named = source.map(|url| Named {
        url,
        file_name: request.file_name,
        size_bytes: request.size_bytes,
    });
    let name = source_name(request.source, named)?;
    if let Some(expected) = &job.expected_sha256 {
        job::normalize_sha256(expected)?;
    }
    let Some(named) = named else {
        if let Some(location) = request.sha256_file {
            job.expected_sha256 = Some(sha256_from_file(location, &name)?);
        }
        return Ok(None);
    };
    if job.expected_sha256.is_none() && request.sha256_file.is_none() {
        return Err(error(
            Code::InvalidArgument,
            "a downloaded image requires its official hash: --sha256 or --sha256-file",
        ));
    }
    job::precheck(job, deps)?;
    if let Some(location) = request.sha256_file {
        job.expected_sha256 = Some(sha256_from_file(location, &name)?);
    }
    let sha256 = job::normalize_sha256(job.expected_sha256.as_deref().unwrap_or_default())?;
    let dest = cached_download(named, request.cache_dir, &sha256, &name, deps, progress)?;
    job.source.clone_from(&dest);
    job.expected_sha256 = Some(sha256);
    Ok(Some(Downloaded(dest)))
}

fn source_name(path: &Path, named: Option<Named<'_>>) -> Result<String, JobError> {
    let Some(Named { url, file_name, .. }) = named else {
        return Ok(path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned()));
    };
    bonk_catalog::download_name(url, file_name)
        .map(str::to_owned)
        .ok_or_else(|| match file_name {
            Some(name) => error(
                Code::InvalidArgument,
                format!("{name}: a file name is one path segment, without / \\ or %"),
            ),
            None => error(
                Code::InvalidArgument,
                format!("{url}: no readable file name in the address"),
            ),
        })
}

fn cached_download(
    named: Named<'_>,
    cache_dir: Option<&Path>,
    sha256: &str,
    name: &str,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<PathBuf, JobError> {
    let (dest, already_kept) = cache_entry(cache_dir, sha256, name)?;
    if already_kept {
        log::info!(target: "bonk::catalog", path = dest.display().to_string().as_str(); "image already downloaded");
    } else {
        fetch_to(named, &dest, deps, progress).map_err(|f| download_error(&f))?;
    }
    Ok(dest)
}

pub(crate) fn kept_or_fetched(
    named: Named<'_>,
    cache_dir: Option<&Path>,
    sha256: &str,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(PathBuf, bool), JobError> {
    let name = source_name(Path::new(named.url), Some(named))?;
    let (dest, already_kept) = cache_entry(cache_dir, sha256, &name)?;
    if !already_kept {
        fetch_to(named, &dest, deps, progress).map_err(|f| catalog_download_error(&f))?;
    }
    Ok((dest, already_kept))
}

fn cache_entry(
    cache_dir: Option<&Path>,
    sha256: &str,
    name: &str,
) -> Result<(PathBuf, bool), JobError> {
    let cache = crate::cache::directory(cache_dir).ok_or_else(|| {
        error(
            Code::DownloadFailed,
            "no known cache directory: give it with --cache-dir",
        )
    })?;
    let dest = crate::cache::image_path(&cache, sha256, name);
    let already_kept = dest.exists();
    Ok((dest, already_kept))
}

fn fetch_to(
    named: Named<'_>,
    dest: &Path,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(), DownloadError> {
    let started = Instant::now();
    let mut first_done = None;
    let stopped = std::cell::Cell::new(false);
    let mut on_advance = |advance: Advance| {
        let base = *first_done.get_or_insert(advance.done);
        let elapsed = started.elapsed();
        let event = Progress {
            phase: Phase::Download,
            bytes_done: advance.done,
            bytes_total: advance.total,
            bytes_per_second: (advance.done - base) as f64 / elapsed.as_secs_f64().max(0.001),
            elapsed_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            copy: None,
        };
        if progress(&event) == Control::Cancel {
            stopped.set(true);
        }
    };
    let cancelled = || stopped.get() || (deps.io.cancelled)();
    let pause = |attempt: u32| {
        for _ in 0..attempt * RETRY_PAUSES {
            (deps.io.pause)();
        }
    };
    let mut hooks = Hooks {
        progress: &mut on_advance,
        cancelled: &cancelled,
        pause: &pause,
        silence_limit: SILENCE_LIMIT,
        size_limit: named.size_bytes,
    };
    bonk_catalog::download(named.url, dest, &mut hooks).map(drop)
}
