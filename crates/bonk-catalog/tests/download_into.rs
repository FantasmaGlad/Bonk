// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

mod support;

use std::fs::{self, File, OpenOptions};
use std::path::Path;
use std::time::Duration;

use bonk_catalog::{Advance, DownloadError, Hooks, download_into};
use support::*;

fn opened(path: &Path) -> File {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .unwrap()
}

fn run(url: &str, path: &Path) -> Result<u64, DownloadError> {
    let mut progress = |_: Advance| {};
    download_into(
        url,
        opened(path),
        &mut Hooks {
            progress: &mut progress,
            cancelled: &|| false,
            pause: &|_| {},
            silence_limit: Duration::from_secs(20),
            size_limit: None,
        },
    )
}

#[test]
fn open_file_receives_the_whole_body_under_its_own_name() {
    let body = data(1 << 20);
    let server = Server::start(body.clone(), |_| Reply::Serve);
    let temp = Temp::new("into-complete");
    assert_eq!(run(&server.url(), &temp.dest()).unwrap(), 1 << 20);
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    assert!(!temp.part().exists());
}

#[test]
fn cut_resumes_in_the_same_open_file() {
    let body = data(3 << 20);
    let server = Server::start(body.clone(), |n| match n {
        0 => Reply::CutAfter(1 << 20),
        _ => Reply::Serve,
    });
    let temp = Temp::new("into-cut");
    run(&server.url(), &temp.dest()).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert!(
        requests[1].contains(&format!("if-range: {ETAG}")),
        "{requests:?}"
    );
}

#[test]
fn bytes_already_in_the_file_are_not_asked_again() {
    let body = data(1 << 20);
    let server = Server::start(body.clone(), |_| Reply::Serve);
    let temp = Temp::new("into-resume");
    fs::write(temp.dest(), &body[..4096]).unwrap();
    run(&server.url(), &temp.dest()).unwrap();
    assert_eq!(fs::read(temp.dest()).unwrap(), body);
    assert_eq!(requested_start(&server.requests()[0]), Some(4096));
}
