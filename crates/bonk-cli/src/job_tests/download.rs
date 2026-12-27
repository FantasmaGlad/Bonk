// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn url_downloads_and_writes_then_serves_the_cache() {
    let body = vec![0xCD; 1 << 20];
    let (url, hits) = serve_file(body.clone());
    let sha = sha256_of(&body);
    let cache = TempSource::path("cache-ok");
    let scenario = Scenario::new();
    let args = [
        "write",
        "usb-a",
        &url,
        "--sha256",
        &sha,
        "--cache-dir",
        &cache.arg(),
        "--yes",
        "--mode",
        "raw",
        "--progress",
        "none",
    ];
    let (code, out, err) = scenario.run(&args);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(scenario.written(1 << 20), body);
    let (code, _, err) = scenario.run(&args);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn wrong_hash_writes_nothing_and_drops_the_file() {
    let (url, hits) = serve_file(vec![0xCD; 1 << 20]);
    let fake_sha = "0".repeat(64);
    let cache = TempSource::path("cache-fake");
    let scenario = Scenario::new();
    let args = [
        "write",
        "usb-a",
        &url,
        "--sha256",
        &fake_sha,
        "--cache-dir",
        &cache.arg(),
        "--yes",
        "--mode",
        "raw",
        "--progress",
        "none",
    ];
    let (code, _, err) = scenario.run(&args);
    assert_eq!(code, EXIT_SOURCE, "{err}");
    assert!(err.contains("E3005"), "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
    assert!(scenario.written(1 << 20).iter().all(|b| *b == 0));
    let (code, _, _) = scenario.run(&args);
    assert_eq!(code, EXIT_SOURCE);
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[test]
fn url_without_hash_or_confirmation_downloads_nothing() {
    let (url, hits) = serve_file(vec![0; 16]);
    let cache = TempSource::path("cache-refusal");
    let scenario = Scenario::new();
    let (code, _, err) =
        scenario.run(&["write", "usb-a", &url, "--yes", "--cache-dir", &cache.arg()]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains("--sha256"), "{err}");
    let fake_sha = "0".repeat(64);
    let (code, _, err) = scenario.run(&[
        "write",
        "usb-a",
        &url,
        "--sha256",
        &fake_sha,
        "--cache-dir",
        &cache.arg(),
    ]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains("E2004"), "{err}");
    let (code, _, err) = scenario.run(&[
        "write",
        "absent",
        &url,
        "--sha256",
        &fake_sha,
        "--yes",
        "--cache-dir",
        &cache.arg(),
    ]);
    assert_ne!(code, 0, "{err}");
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn hash_reads_from_a_local_or_remote_sums_file() {
    let body = vec![0xEF; 1 << 20];
    let (url, _) = serve_file(body.clone());
    let sha = sha256_of(&body);
    let line = format!("{sha}  image.img\n");
    let local = TempSource::from_bytes("sums", line.as_bytes());
    let (distant, _) = serve_file(line.into_bytes());
    let empty = TempSource::from_bytes("empty-sums", b"# nothing\n");
    let scenario = Scenario::new();
    for (sums, expected) in [(local.arg(), 0), (distant, 0), (empty.arg(), EXIT_USAGE)] {
        let cache = TempSource::path("cache-sums");
        let (code, out, err) = scenario.run(&[
            "write",
            "usb-a",
            &url,
            "--sha256-file",
            &sums,
            "--cache-dir",
            &cache.arg(),
            "--yes",
            "--mode",
            "raw",
            "--progress",
            "none",
        ]);
        assert_eq!(code, expected, "{sums}: {out}{err}");
        if expected == 0 {
            assert_eq!(err, "", "{sums}");
            assert_eq!(scenario.written(1 << 20), body);
        } else {
            assert!(err.contains("image.img"), "{err}");
        }
    }
}

#[test]
fn refused_resume_after_a_cut_starts_over_and_writes() {
    let body: Vec<u8> = (0..1 << 20).map(|n: u32| n.to_le_bytes()[1]).collect();
    let resumed = 800_000;
    let sha = sha256_of(&body);
    let url = cut_then_whole(body.clone(), resumed);
    let cache = TempSource::path("cache-restart");
    let dest = crate::cache::image_path(std::path::Path::new(&cache.arg()), &sha, "image.img");
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    std::fs::write(format!("{}.part", dest.display()), &body[..resumed]).unwrap();
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &url,
        "--sha256",
        &sha,
        "--cache-dir",
        &cache.arg(),
        "--yes",
        "--mode",
        "raw",
        "--progress",
        "none",
    ]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(scenario.written(1 << 20), body);
}

#[test]
fn permanent_cut_is_reported_by_its_code_without_touching_the_media() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://127.0.0.1:{}/image.img",
        listener.local_addr().unwrap().port()
    );
    drop(listener);
    let fake_sha = "0".repeat(64);
    let cache = TempSource::path("cache-coupe");
    let scenario = Scenario::new();
    let (code, _, err) = scenario.run(&[
        "write",
        "usb-a",
        &url,
        "--sha256",
        &fake_sha,
        "--cache-dir",
        &cache.arg(),
        "--yes",
    ]);
    assert_eq!(code, EXIT_SOURCE, "{err}");
    assert!(err.contains("E3008"), "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
}

#[test]
fn json_stream_ends_with_an_error_event_and_its_code() {
    let source = TempSource::new("stream-error", 4096);
    let fake_sha = "0".repeat(64);
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--mode",
        "raw",
        "--sha256",
        &fake_sha,
        "--progress",
        "json",
    ]);
    assert_eq!(code, EXIT_SOURCE, "{err}");
    let last: serde_json::Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
    assert_eq!(last["event"], "error", "{out}");
    assert_eq!(last["code"], "E3005", "{out}");
    assert!(err.contains("E3005"), "{err}");
}

#[test]
fn share_url_is_kept_under_the_given_name() {
    let body = vec![0xAB; 1 << 20];
    let (url, hits) = serve_file(body.clone());
    let sha = sha256_of(&body);
    let scenario = Scenario::new();
    for (name, expected, kept) in [
        ("GLF-OS-STABLE.iso", 0, Some("GLF-OS-STABLE.iso")),
        ("../evade.iso", EXIT_USAGE, None),
    ] {
        let cache = TempSource::path("cache-name");
        let (code, out, err) = scenario.run(&[
            "write",
            "usb-a",
            &url,
            "--sha256",
            &sha,
            "--file-name",
            name,
            "--cache-dir",
            &cache.arg(),
            "--yes",
            "--mode",
            "raw",
            "--progress",
            "none",
        ]);
        assert_eq!(code, expected, "{name}: {out}{err}");
        if let Some(kept) = kept {
            let path = crate::cache::image_path(std::path::Path::new(&cache.arg()), &sha, kept);
            assert!(path.is_file(), "{}", path.display());
        } else {
            assert!(err.contains("one path segment"), "{err}");
        }
    }
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn bonk_info_reads_a_remote_iso_by_pieces_and_gives_its_vault_family() {
    let iso = bonk_core::iso9660::testing::image(
        "d-live 13",
        &[("live/vmlinuz", 1), ("live/initrd.img", 1)],
    );
    let (url, _) = serve_ranges(iso);
    let scenario = Scenario::new();
    let (code, out, err) = scenario.run(&["info", &url]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains(&format!("Source: {url}")), "{out}");
    assert!(out.contains("Vault: Debian live, for x86_64 PCs"), "{out}");
    let (_, json, _) = scenario.run(&["info", &url, "--json"]);
    let report: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    assert_eq!(report["vault"]["family"], "debian_live");
    assert_eq!(report["vault"]["arch"], "x86_64");
    assert!(scenario.log().is_empty(), "no disk touched");
}

#[test]
fn bonk_info_refuses_a_server_that_would_send_the_whole_image() {
    let (url, hits) = serve_file(vec![0; 1 << 20]);
    let (code, out, err) = Scenario::new().run(&["info", &url]);
    assert_ne!(code, 0);
    assert!(out.is_empty(), "{out}");
    assert!(
        err.contains("[E3008]") && err.contains("partial requests"),
        "{err}"
    );
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn catalog_image_missing_at_the_publisher_says_the_catalog_will_pick_it_up() {
    use crate::errors::Code;
    use bonk_catalog::DownloadError;
    let url = "https://h/x.iso".to_owned();
    let cases = [
        (
            DownloadError::Refused {
                url: url.clone(),
                status: 404,
            },
            true,
        ),
        (
            DownloadError::Refused {
                url: url.clone(),
                status: 410,
            },
            true,
        ),
        (
            DownloadError::Refused {
                url: url.clone(),
                status: 503,
            },
            false,
        ),
        (DownloadError::Network(format!("{url}: reset")), false),
    ];
    for (failure, replaced) in cases {
        let error = crate::fetch::catalog_download_error(&failure);
        assert_eq!(error.code, Code::DownloadFailed, "{failure}");
        assert!(
            error.message.starts_with(&failure.to_string()),
            "{}",
            error.message
        );
        assert_eq!(
            error.message.contains("next publication"),
            replaced,
            "{}",
            error.message
        );
    }
    let error = crate::fetch::catalog_download_error(&DownloadError::Cancelled);
    assert_eq!(error.code, Code::Cancelled);
}

#[test]
fn catalog_image_longer_than_its_signed_size_is_refused_and_not_kept() {
    use crate::errors::Code;
    let body = vec![0xCD; 1 << 20];
    let (url, _) = serve_file(body.clone());
    let sha = sha256_of(&body);
    let cache = TempSource::path("cache-over");
    let scenario = Scenario::new();
    let (io, enumerate) = (scenario.io(), scenario.enumerate());
    let deps = bonk_ops::job::Deps {
        enumerate: &enumerate,
        io: &io,
    };
    let fetch = |size_bytes| {
        let named = crate::fetch::Named {
            url: &url,
            file_name: None,
            size_bytes: Some(size_bytes),
        };
        let cache_dir = PathBuf::from(cache.arg());
        crate::fetch::kept_or_fetched(named, Some(&cache_dir), &sha, &deps, &mut |_| {
            bonk_core::write::Control::Continue
        })
    };
    let error = fetch((1 << 20) - 1).expect_err("one byte too many");
    assert_eq!(error.code, Code::DownloadFailed, "{}", error.message);
    let (kept, already_kept) = fetch(1 << 20).expect("the signed size");
    assert!(!already_kept);
    assert_eq!(std::fs::read(kept).unwrap(), body);
}
