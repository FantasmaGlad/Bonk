// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

mod support;

use std::io::ErrorKind;

use bonk_catalog::{DownloadError, RemoteFile};
use support::*;

const LEN: usize = (1 << 20) + 123;

fn read(remote: &RemoteFile, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0; len];
    remote.read_exact_at(offset, &mut buf)?;
    Ok(buf)
}

#[test]
fn scattered_pieces_read_without_downloading_everything() {
    let body = data(LEN);
    let server = Server::start(body.clone(), |_| Reply::Serve);
    let remote = RemoteFile::open(&server.url()).unwrap();
    assert_eq!(remote.len(), LEN as u64);
    let cases: [(usize, usize); 4] = [(0, 16), (32_768, 2048), (262_140, 10), (LEN - 5, 5)];
    for (offset, len) in cases {
        assert_eq!(
            read(&remote, offset as u64, len).unwrap(),
            body[offset..offset + len],
            "{offset}"
        );
    }
    let requests = server.requests();
    assert!(
        requests.iter().all(|r| r.contains("range: bytes=")),
        "{requests:?}"
    );
    assert!(
        requests[1..]
            .iter()
            .all(|r| r.contains(&format!("if-range: {ETAG}"))),
        "{requests:?}"
    );
}

#[test]
fn after_a_redirect_each_piece_is_asked_from_the_same_mirror() {
    let body = data(LEN);
    let server = Server::start(body.clone(), |_| Reply::Redirect);
    let remote = RemoteFile::open(&server.url()).unwrap();
    assert_eq!(read(&remote, 600_000, 16).unwrap(), body[600_000..600_016]);
    let requests = server.requests();
    assert!(requests[0].starts_with("get /image.iso "), "{requests:?}");
    assert!(
        requests[1..]
            .iter()
            .all(|r| r.starts_with("get /mirror.iso ")),
        "{requests:?}"
    );
}

#[test]
fn piece_already_read_is_not_asked_again() {
    let server = Server::start(data(LEN), |_| Reply::Serve);
    let remote = RemoteFile::open(&server.url()).unwrap();
    read(&remote, 40_000, 4096).unwrap();
    let before = server.requests().len();
    read(&remote, 40_000, 4096).unwrap();
    read(&remote, 41_000, 100).unwrap();
    assert_eq!(server.requests().len(), before);
}

#[test]
fn nothing_is_asked_past_the_end() {
    let server = Server::start(data(LEN), |_| Reply::Serve);
    let remote = RemoteFile::open(&server.url()).unwrap();
    let before = server.requests().len();
    let error = read(&remote, LEN as u64 - 2, 4).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnexpectedEof);
    assert_eq!(server.requests().len(), before);
}

#[test]
fn server_without_range_requests_is_refused_at_open() {
    let server = Server::start(data(LEN), |_| Reply::IgnoreRange);
    let error = RemoteFile::open(&server.url()).unwrap_err();
    assert!(matches!(error, DownloadError::Inconsistent(_)), "{error}");
    assert!(error.to_string().contains("partial"), "{error}");
}

#[test]
fn later_full_response_says_the_file_changed() {
    let server = Server::start(data(LEN), |n| match n {
        0 => Reply::Serve,
        _ => Reply::IgnoreRange,
    });
    let remote = RemoteFile::open(&server.url()).unwrap();
    let error = read(&remote, 600_000, 16).unwrap_err();
    assert!(error.to_string().contains("changed"), "{error}");
}

#[test]
fn misplaced_response_is_refused() {
    let server = Server::start(data(LEN), |n| match n {
        0 => Reply::Serve,
        _ => Reply::WrongStart,
    });
    let remote = RemoteFile::open(&server.url()).unwrap();
    assert!(read(&remote, 600_000, 16).is_err());
}

#[test]
fn missing_page_is_reported_with_its_status() {
    let server = Server::start(Vec::new(), |_| Reply::Status(404));
    let error = RemoteFile::open(&server.url()).unwrap_err();
    assert!(
        matches!(error, DownloadError::Refused { status: 404, .. }),
        "{error}"
    );
}

#[test]
fn only_https_is_allowed_off_this_machine() {
    let error = RemoteFile::open("http://example.org/image.iso").unwrap_err();
    assert!(matches!(error, DownloadError::Scheme(_)), "{error}");
}
