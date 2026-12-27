// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::cell::Cell;
use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use bonk_catalog::{Advance, DownloadError, Hooks, SILENCE_LIMIT};
use bonk_core::write::{Phase, hash_stream};
use bonk_ops::errors::Code;
use bonk_ui::event::Event;
use serde_json::{Value, json};

use crate::screen::CANCEL;
use crate::writer::{push, report};

const HASH_CHUNK: usize = 4 << 20;
const REPORT_STEP: u64 = 4 << 20;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) code: Code,
    pub(crate) message: String,
}

impl Failure {
    fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn to_json(&self) -> Value {
        json!({"error": self.message, "code": self.code.id()})
    }
}

pub(crate) fn saved(result: Result<u64, Failure>) -> Value {
    match result {
        Ok(bytes) => json!({ "bytes": bytes }),
        Err(failure) => failure.to_json(),
    }
}

pub(crate) fn download(
    file: File,
    url: &str,
    sha256: &str,
    signed_size: Option<u64>,
    free: u64,
) -> Result<u64, Failure> {
    let unreadable =
        |error: std::io::Error| Failure::new(Code::SourceUnreadable, error.to_string());
    let mut reader = file.try_clone().map_err(unreadable)?;
    let bytes = received(
        file,
        url,
        signed_size,
        free,
        DownloadError::of_catalog_image,
    )?;
    reader.seek(SeekFrom::Start(0)).map_err(unreadable)?;
    let actual = hash_stream(&mut reader, Some(bytes), HASH_CHUNK, &mut report)
        .map_err(|error| Failure::new(Code::SourceUnreadable, error.to_string()))?;
    if !actual.eq_ignore_ascii_case(sha256) {
        return Err(Failure::new(
            Code::SourceHashMismatch,
            format!("SHA-256 {actual}, the catalog gives {sha256}; the file was removed"),
        ));
    }
    Ok(bytes)
}

pub(crate) fn source(
    file: File,
    url: &str,
    signed_size: Option<u64>,
    free: u64,
) -> Result<u64, Failure> {
    received(file, url, signed_size, free, DownloadError::to_string)
}

fn received(
    file: File,
    url: &str,
    signed_size: Option<u64>,
    free: u64,
    describe: fn(&DownloadError) -> String,
) -> Result<u64, Failure> {
    let needed = Cell::new(None);
    fetch(file, url, signed_size, free, &needed).map_err(|error| match (error, needed.get()) {
        (DownloadError::Cancelled, Some(total)) => Failure::new(
            Code::DownloadFailed,
            format!("not enough free space on the phone: {total} bytes needed"),
        ),
        (DownloadError::Cancelled, None) => Failure::new(Code::Cancelled, "download cancelled"),
        (error, _) => Failure::new(Code::DownloadFailed, describe(&error)),
    })
}

fn fetch(
    file: File,
    url: &str,
    signed_size: Option<u64>,
    free: u64,
    needed: &Cell<Option<u64>>,
) -> Result<u64, DownloadError> {
    let started = Instant::now();
    let mut reported = None;
    let mut progress = |advance: Advance| {
        if advance.total.is_some_and(|total| total > free) {
            needed.set(advance.total);
        }
        let due = reported.is_none_or(|last| advance.received - last >= REPORT_STEP);
        if due || Some(advance.done) == advance.total {
            reported = Some(advance.received);
            push(Event::Progress {
                phase: Phase::Download,
                done: advance.done,
                total: advance.total,
                rate: advance.received as f64 / started.elapsed().as_secs_f64().max(0.001),
                copy: None,
            });
        }
    };
    let cancelled = || needed.get().is_some() || CANCEL.load(Ordering::SeqCst);
    let pause = |attempt: u32| std::thread::sleep(Duration::from_secs(u64::from(attempt)));
    bonk_catalog::download_into(
        url,
        file,
        &mut Hooks {
            progress: &mut progress,
            cancelled: &cancelled,
            pause: &pause,
            silence_limit: SILENCE_LIMIT,
            size_limit: signed_size,
        },
    )
}

#[cfg(test)]
mod tests {
    use std::io::{self, Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;

    use super::*;

    const BODY: &[u8] = b"image bytes";
    const OTHER_SHA256: &str = "7c0f4a8aa8a8e1c4c3d6c95b1b8b7d1d5ad0d6d40fdbe2ea19d2c1d8b4b3a9a1";

    fn served(status: &'static str, body: &'static [u8]) -> io::Result<String> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut request = [0; 2048];
                let _ = stream.read(&mut request);
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            }
        });
        Ok(format!("http://{address}/image.iso"))
    }

    fn cut_then_whole(body: Vec<u8>, resumed: usize) -> io::Result<String> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        std::thread::spawn(move || {
            for (n, mut stream) in listener.incoming().flatten().enumerate() {
                let mut request = [0; 2048];
                let _ = stream.read(&mut request);
                let size = body.len();
                let (head, sent) = if n == 0 {
                    let last = size - 1;
                    let left = size - resumed;
                    (
                        format!(
                            "206 P\r\nContent-Range: bytes {resumed}-{last}/{size}\r\nContent-Length: {left}"
                        ),
                        &body[resumed..resumed + 1000],
                    )
                } else {
                    (format!("200 OK\r\nContent-Length: {size}"), &body[..])
                };
                let _ = write!(stream, "HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
                let _ = stream.write_all(sent);
            }
        });
        Ok(format!("http://{address}/image.iso"))
    }

    fn scratch(tag: &str) -> io::Result<(PathBuf, File)> {
        let path =
            std::env::temp_dir().join(format!("bonk-android-image-{tag}-{}", std::process::id()));
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&path)?;
        Ok((path, file))
    }

    fn sha256_of(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    #[test]
    fn signed_bytes_are_kept_and_counted() -> io::Result<()> {
        let (path, file) = scratch("kept")?;
        let result = download(
            file,
            &served("200 OK", BODY)?,
            &sha256_of(BODY),
            None,
            u64::MAX,
        );
        assert_eq!(result, Ok(BODY.len() as u64));
        assert_eq!(std::fs::read(&path)?, BODY);
        std::fs::remove_file(path)
    }

    #[test]
    fn other_bytes_are_refused_with_the_hash_code() -> io::Result<()> {
        let (path, file) = scratch("other")?;
        let failure = download(file, &served("200 OK", BODY)?, OTHER_SHA256, None, u64::MAX).err();
        assert_eq!(failure.map(|f| f.code), Some(Code::SourceHashMismatch));
        std::fs::remove_file(path)
    }

    #[test]
    fn an_image_larger_than_the_free_space_stops_at_once() -> io::Result<()> {
        let (path, file) = scratch("full")?;
        let failure = download(file, &served("200 OK", BODY)?, &sha256_of(BODY), None, 4).err();
        assert!(
            failure
                .as_ref()
                .is_some_and(|f| f.code == Code::DownloadFailed
                    && f.message.contains("not enough free space")),
            "{failure:?}"
        );
        std::fs::remove_file(path)
    }

    #[test]
    fn a_source_is_kept_without_a_hash_check() -> io::Result<()> {
        let (path, file) = scratch("source")?;
        let result = source(file, &served("200 OK", BODY)?, None, u64::MAX);
        assert_eq!(result, Ok(BODY.len() as u64));
        assert_eq!(std::fs::read(&path)?, BODY);
        std::fs::remove_file(path)
    }

    #[test]
    fn a_refused_resume_after_a_cut_starts_over() -> io::Result<()> {
        let body: Vec<u8> = (0..5 << 20).map(|n: u32| n.to_le_bytes()[1]).collect();
        let resumed = 9 << 19;
        let (path, mut file) = scratch("restart")?;
        file.write_all(&body[..resumed])?;
        let url = cut_then_whole(body.clone(), resumed)?;
        let result = download(file, &url, &sha256_of(&body), None, u64::MAX);
        assert_eq!(result, Ok(body.len() as u64));
        assert_eq!(std::fs::read(&path)?, body);
        std::fs::remove_file(path)
    }

    #[test]
    fn a_removed_file_says_the_catalog_will_follow() -> io::Result<()> {
        let (path, file) = scratch("gone")?;
        let failure = download(
            file,
            &served("404 Not Found", b"")?,
            OTHER_SHA256,
            None,
            u64::MAX,
        )
        .err();
        assert!(
            failure.as_ref().is_some_and(
                |f| f.code == Code::DownloadFailed && f.message.contains("next publication")
            ),
            "{failure:?}"
        );
        std::fs::remove_file(path)
    }

    fn stopped_past_the_signed_size(failure: Option<Failure>) {
        assert!(
            failure
                .as_ref()
                .is_some_and(|f| f.code == Code::DownloadFailed
                    && f.message.contains("more than the 4 bytes expected")),
            "{failure:?}"
        );
    }

    #[test]
    fn a_catalog_image_stops_past_its_signed_size() -> io::Result<()> {
        let (path, file) = scratch("signed")?;
        let url = served("200 OK", BODY)?;
        stopped_past_the_signed_size(
            download(file, &url, &sha256_of(BODY), Some(4), u64::MAX).err(),
        );
        std::fs::remove_file(path)
    }

    #[test]
    fn a_source_to_write_stops_past_its_signed_size() -> io::Result<()> {
        let (path, file) = scratch("signed-source")?;
        let url = served("200 OK", BODY)?;
        stopped_past_the_signed_size(source(file, &url, Some(4), u64::MAX).err());
        std::fs::remove_file(path)
    }
}
