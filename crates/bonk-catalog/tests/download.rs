// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

mod support;

use std::cell::Cell;
use std::fs;
use std::io::Write;
use std::time::Duration;

use bonk_catalog::{
    Advance, Caches, DownloadError, Hooks, download, fetch_limited, fetch_text, fetch_through,
    is_url,
};
use support::*;

fn run(url: &str, dest: &std::path::Path) -> Result<u64, DownloadError> {
    run_with(url, dest, &|| false, Duration::from_secs(20), None)
}

fn run_capped(url: &str, dest: &std::path::Path, limit: u64) -> Result<u64, DownloadError> {
    run_with(url, dest, &|| false, Duration::from_secs(20), Some(limit))
}

fn run_with(
    url: &str,
    dest: &std::path::Path,
    cancelled: &dyn Fn() -> bool,
    silence_limit: Duration,
    size_limit: Option<u64>,
) -> Result<u64, DownloadError> {
    let mut progress = |_: Advance| {};
    download(
        url,
        dest,
        &mut Hooks {
            progress: &mut progress,
            cancelled,
            pause: &|_| {},
            silence_limit,
            size_limit,
        },
    )
}

#[test]
fn complete_download_takes_the_final_name() {
    let body = data(1 << 20);
    let server = Server::start(body.clone(), |_| Reply::Serve);
    let temp = Temp::new("complete");
    assert_eq!(run(&server.url(), &temp.dest()).unwrap(), 1 << 20);
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    assert!(!temp.part().exists());
}

#[test]
fn cut_resumes_alone_without_asking_for_everything_again() {
    let body = data(3 << 20);
    let server = Server::start(body.clone(), |n| match n {
        0 => Reply::CutAfter(1 << 20),
        _ => Reply::Serve,
    });
    let temp = Temp::new("cut");
    run(&server.url(), &temp.dest()).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert!(
        requested_start(&requests[1]).is_some_and(|start| start > 0),
        "{requests:?}"
    );
    assert!(
        requests[1].contains(&format!("if-range: {ETAG}")),
        "{requests:?}"
    );
}

#[test]
fn received_bytes_keep_growing_when_a_refused_resume_starts_over() {
    let body = data(1 << 20);
    let server = Server::start(body.clone(), |n| match n {
        0 => Reply::CutAfter(700_000),
        _ => Reply::IgnoreRange,
    });
    let temp = Temp::new("received");
    let mut seen = Vec::new();
    let mut progress = |advance: Advance| seen.push(advance);
    let mut hooks = Hooks {
        progress: &mut progress,
        cancelled: &|| false,
        pause: &|_| {},
        silence_limit: Duration::from_secs(20),
        size_limit: None,
    };
    download(&server.url(), &temp.dest(), &mut hooks).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    assert!(seen.windows(2).any(|pair| pair[1].done < pair[0].done));
    assert!(
        seen.windows(2)
            .all(|pair| pair[1].received > pair[0].received)
    );
    let last = seen.last().unwrap();
    assert_eq!(last.done, 1 << 20);
    assert!(last.received > last.done);
}

#[test]
fn partial_file_stays_after_a_failure_and_serves_the_next_time() {
    let body = data(1 << 20);
    let cut = 400_000;
    let first = Server::start(body.clone(), move |n| match n {
        0 => Reply::CutAfter(cut),
        _ => Reply::Status(503),
    });
    let temp = Temp::new("twice");
    assert!(matches!(
        run(&first.url(), &temp.dest()),
        Err(DownloadError::Network(_))
    ));
    assert!(!temp.dest().exists());
    let kept = fs::metadata(temp.part()).unwrap().len();
    assert!(kept > 0);

    let second = Server::start(body.clone(), |_| Reply::Serve);
    run(&second.url(), &temp.dest()).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    assert_eq!(
        requested_start(&second.requests()[0]),
        usize::try_from(kept).ok()
    );
}

#[test]
fn file_changed_on_the_server_starts_over() {
    let body = data(1 << 20);
    let server = Server::start(body.clone(), |_| Reply::Serve);
    let temp = Temp::new("change");
    fs::write(temp.part(), b"older version").unwrap();
    fs::write(temp.0.join("image.iso.part.validator"), "\"v0\"").unwrap();
    run(&server.url(), &temp.dest()).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
}

#[test]
fn validator_file_under_its_former_name_is_taken_over() {
    let body = data(1 << 20);
    let server = Server::start(body.clone(), |_| Reply::Serve);
    let temp = Temp::new("former-validator");
    fs::write(temp.part(), b"older version").unwrap();
    let former = temp.0.join("image.iso.part.validateur");
    fs::write(&former, "\"v0\"").unwrap();
    run(&server.url(), &temp.dest()).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    assert!(!former.exists());
    assert!(!temp.0.join("image.iso.part.validator").exists());
}

#[test]
fn server_without_resume_sends_everything_and_the_file_stays_right() {
    let body = data(1 << 20);
    let server = Server::start(body.clone(), |_| Reply::IgnoreRange);
    let temp = Temp::new("no-range");
    fs::write(temp.part(), &body[..1000]).unwrap();
    run(&server.url(), &temp.dest()).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
}

#[test]
fn misplaced_partial_response_is_refused_keeping_nothing() {
    let server = Server::start(data(4096), |_| Reply::WrongStart);
    let temp = Temp::new("misplaced");
    fs::write(temp.part(), [0; 100]).unwrap();
    assert!(matches!(
        run(&server.url(), &temp.dest()),
        Err(DownloadError::Inconsistent(_))
    ));
    assert_eq!(fs::metadata(temp.part()).unwrap().len(), 0);
}

#[test]
fn partial_file_already_complete_finishes_receiving_nothing() {
    let body = data(4096);
    let server = Server::start(body.clone(), |_| Reply::Serve);
    let temp = Temp::new("already-complete");
    fs::write(temp.part(), &body).unwrap();
    run(&server.url(), &temp.dest()).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
}

#[test]
fn missing_page_is_final_at_once() {
    let server = Server::start(Vec::new(), |_| Reply::Status(404));
    let temp = Temp::new("missing");
    assert!(matches!(
        run(&server.url(), &temp.dest()),
        Err(DownloadError::Refused { status: 404, .. })
    ));
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn body_longer_than_the_expected_size_is_refused_keeping_nothing() {
    const LIMIT: u64 = 1 << 20;
    for (reply, tag) in [(Reply::Serve, "announced"), (Reply::Unsized, "unannounced")] {
        let server = Server::start(data(3 << 20), move |_| reply.clone());
        let temp = Temp::new(&format!("over-{tag}"));
        assert!(
            matches!(
                run_capped(&server.url(), &temp.dest(), LIMIT),
                Err(DownloadError::Inconsistent(_))
            ),
            "{tag}"
        );
        assert!(!temp.dest().exists(), "{tag}");
        assert_eq!(fs::metadata(temp.part()).unwrap().len(), 0, "{tag}");
        assert_eq!(server.requests().len(), 1, "{tag}");
    }
}

#[test]
fn body_of_the_expected_size_is_kept() {
    let body = data(1 << 20);
    for (reply, tag) in [(Reply::Serve, "announced"), (Reply::Unsized, "unannounced")] {
        let server = Server::start(body.clone(), move |_| reply.clone());
        let temp = Temp::new(&format!("exact-{tag}"));
        assert_eq!(
            run_capped(&server.url(), &temp.dest(), 1 << 20).unwrap(),
            1 << 20,
            "{tag}"
        );
        assert_eq!(fs::read(temp.dest()).unwrap(), body, "{tag}");
    }
}

#[test]
fn partial_file_longer_than_the_expected_size_starts_over() {
    let body = data(4096);
    let server = Server::start(body.clone(), |_| Reply::Serve);
    let temp = Temp::new("part-over");
    fs::write(temp.part(), data(8192)).unwrap();
    run_capped(&server.url(), &temp.dest(), 4096).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    assert_eq!(requested_start(&server.requests()[0]), None);
}

#[test]
fn silent_server_is_dropped_after_several_attempts() {
    let server = Server::start(Vec::new(), |_| Reply::Mute);
    let temp = Temp::new("mute");
    let result = run_with(
        &server.url(),
        &temp.dest(),
        &|| false,
        Duration::from_millis(20),
        None,
    );
    assert!(matches!(result, Err(DownloadError::Network(_))));
}

#[test]
fn cancel_keeps_the_partial_file() {
    let body = data(8 << 20);
    let server = Server::start(body, |_| Reply::Serve);
    let temp = Temp::new("cancelled");
    let calls = Cell::new(0);
    let cancelled = || {
        calls.set(calls.get() + 1);
        calls.get() > 3
    };
    assert!(matches!(
        run_with(
            &server.url(),
            &temp.dest(),
            &cancelled,
            Duration::from_secs(20),
            None
        ),
        Err(DownloadError::Cancelled)
    ));
    assert!(!temp.dest().exists());
    assert!(temp.part().exists());
}

#[test]
fn only_https_is_allowed_off_this_machine() {
    let temp = Temp::new("schema");
    for url in [
        "http://example.org/a.iso",
        "ftp://example.org/a.iso",
        "http://127.0.0.1.example.org/a.iso",
    ] {
        assert!(
            matches!(run(url, &temp.dest()), Err(DownloadError::Scheme(_))),
            "{url}"
        );
    }
    assert!(matches!(
        fetch_text("http://example.org/SHA256SUMS"),
        Err(DownloadError::Scheme(_))
    ));
}

#[test]
fn hash_text_reads_and_a_missing_page_is_reported() {
    let server = Server::start(b"content".to_vec(), |n| match n {
        0 => Reply::Serve,
        _ => Reply::Status(404),
    });
    assert_eq!(fetch_text(&server.url()).unwrap(), "content");
    assert!(matches!(
        fetch_text(&server.url()),
        Err(DownloadError::Refused { status: 404, .. })
    ));
}

#[test]
fn catalog_file_arrives_compressed_and_reads_as_is() {
    let body = b"{\"schema_version\":2}".repeat(50);
    let server = Server::start(body.clone(), |_| Reply::Gzip);
    assert_eq!(
        fetch_limited(&server.url(), body.len() as u64).unwrap(),
        body
    );
    assert!(server.requests()[0].contains("accept-encoding: gzip"));
}

#[test]
fn a_read_that_bypasses_caches_says_so_without_touching_the_address() {
    let server = Server::start(b"content".to_vec(), |_| Reply::Serve);
    for (caches, asked) in [(Caches::Allowed, false), (Caches::Bypassed, true)] {
        assert_eq!(fetch_through(&server.url(), 7, caches).unwrap(), b"content");
        let request = server.requests().pop().unwrap();
        assert!(request.starts_with("get /image.iso http/1.1"), "{request}");
        assert_eq!(request.contains("cache-control: no-cache"), asked);
    }
}

#[test]
fn compressed_response_stays_within_the_expected_size_once_decompressed() {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&vec![0u8; 1 << 20]).unwrap();
    let bomb = encoder.finish().unwrap();
    assert!(bomb.len() < 2048);
    let server = Server::start(Vec::new(), move |_| Reply::Raw(bomb.clone()));
    let error = fetch_limited(&server.url(), 4096).unwrap_err();
    assert!(error.to_string().contains("once decompressed"), "{error}");
}

#[test]
fn image_is_requested_without_compression() {
    let body = data(4096);
    let server = Server::start(body.clone(), |_| Reply::Gzip);
    let temp = Temp::new("identity");
    assert_eq!(run(&server.url(), &temp.dest()).unwrap(), body.len() as u64);
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    assert!(server.requests()[0].contains("accept-encoding: identity"));
}

#[test]
fn published_file_reads_up_to_its_signed_size() {
    let body = data(1_429_504);
    let server = Server::start(body.clone(), |_| Reply::Serve);
    assert_eq!(
        fetch_limited(&server.url(), body.len() as u64).unwrap(),
        body
    );
    assert!(fetch_limited(&server.url(), body.len() as u64 - 1).is_err());
}

#[test]
fn web_address_is_recognized_by_its_scheme() {
    assert!(is_url("https://a.org/x") && is_url("http://a.org/x"));
    assert!(!is_url("/home/a/https://x") && !is_url("image.iso"));
}
