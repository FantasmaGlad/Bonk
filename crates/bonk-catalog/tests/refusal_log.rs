// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::{Mutex, PoisonError};

use bonk_catalog::manifest::{CatalogError, SavedReason, load};
use log::{Level, Log, Metadata, Record};
use ring::signature::{Ed25519KeyPair, KeyPair};

static LINES: Mutex<Vec<(Level, String)>> = Mutex::new(Vec::new());

struct Journal;

impl Log for Journal {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        LINES
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((record.level(), record.args().to_string()));
    }

    fn flush(&self) {}
}

fn logged(level: Level, text: &str) -> usize {
    let lines = LINES.lock().unwrap_or_else(PoisonError::into_inner);
    lines
        .iter()
        .filter(|(at, line)| *at == level && line == text)
        .count()
}

fn manifest(sequence: u64) -> Vec<u8> {
    format!(
        r#"{{"schema_version":2,"sequence":{sequence},"expires_unix":9,"families":[],"images":[]}}"#
    )
    .into_bytes()
}

#[test]
fn a_refused_catalog_and_an_unsaved_copy_are_written_to_the_log()
-> Result<(), Box<dyn std::error::Error>> {
    log::set_logger(&Journal)?;
    log::set_max_level(log::LevelFilter::Trace);
    let key = Ed25519KeyPair::from_seed_unchecked(&[1; 32]).map_err(|error| error.to_string())?;
    let public = key.public_key().as_ref().try_into()?;
    let dir = std::env::temp_dir().join(format!("bonk-refusal-{}", std::process::id()));
    let read = |served: Vec<u8>, signed: &[u8]| {
        let signature = key.sign(signed).as_ref().to_vec();
        load("https://c/", &dir, 1, &[public], &|url, _, _| {
            Ok(if url.ends_with(".sig") {
                signature.clone()
            } else {
                served.clone()
            })
        })
    };
    let refused = "catalog received and refused";
    let replaced = "the catalog received is refused and not used: the saved copy is";
    assert_eq!(
        read(manifest(6), &manifest(5)),
        Err(CatalogError::BadSignature)
    );
    assert_eq!(logged(Level::Warn, refused), 2);
    assert_eq!(logged(Level::Error, replaced), 0, "no copy yet");
    assert_eq!(read(manifest(5), &manifest(5))?.saved, None);
    let kept = read(manifest(6), &manifest(5))?;
    assert_eq!(kept.saved, Some(SavedReason::Refused));
    assert_eq!(logged(Level::Warn, refused), 4);
    assert_eq!(logged(Level::Error, replaced), 1);
    let held = std::fs::File::create(dir.join("catalog.lock"))?;
    held.lock()?;
    let shown = read(manifest(7), &manifest(7))?;
    assert_eq!((shown.catalog.sequence, shown.saved), (7, None));
    assert_eq!(logged(Level::Warn, "catalog copy not saved"), 1);
    drop(held);
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
