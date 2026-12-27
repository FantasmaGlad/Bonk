// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs;
use std::path::PathBuf;

use super::load::*;
use super::verify::*;
use super::*;
use ring::signature::{Ed25519KeyPair, KeyPair};

mod cache;
mod fields;
mod grub;
mod signature;

const NOW: u64 = 1_000;

fn pair(seed: u8) -> Result<(Ed25519KeyPair, [u8; 32]), Box<dyn std::error::Error>> {
    let pair = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).map_err(|e| e.to_string())?;
    let public = pair.public_key().as_ref().try_into()?;
    Ok((pair, public))
}

fn manifest(sequence: u64, expires: u64, images: &str) -> Vec<u8> {
    format!(
        r#"{{"schema_version":2,"sequence":{sequence},"expires_unix":{expires},"families":[{}],"images":[{images}]}}"#,
        families()
    )
    .into_bytes()
}

fn families() -> String {
    let sha = "b".repeat(64);
    ["debian", "windows"]
        .map(|id| {
            format!(
                r#"{{"id":"{id}","name":"{id}","icon":"icons/{id}.svg","icon_sha256":"{sha}"}}"#
            )
        })
        .join(",")
}

fn debian() -> String {
    format!(
        r#"{{"id":"debian-13-netinst-x86_64","family":"debian","name":"Debian","version":"13.6","channel":"stable","released":"2026-01-10","edition":"netinst","arch":"x86_64","homepage":"https://www.debian.org/","url":"https://cdimage.debian.org/x.iso","sha256":"{}","size_bytes":123}}"#,
        "a".repeat(64)
    )
}

fn windows() -> String {
    r#"{"id":"windows-11-x86_64","family":"windows","name":"Windows","version":"11","channel":"stable","released":"2021-10-05","arch":"x86_64","homepage":"https://www.microsoft.com/","official_page":"https://www.microsoft.com/software-download/windows11"}"#.to_owned()
}

fn check(
    bytes: &[u8],
    key: &Ed25519KeyPair,
    keys: &[[u8; 32]],
    seen: u64,
) -> Result<Catalog, CatalogError> {
    let signature = key.sign(bytes);
    verify(
        bytes,
        signature.as_ref(),
        &Trust {
            keys,
            now_unix: NOW,
            seen_sequence: seen,
        },
    )
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        Self(std::env::temp_dir().join(format!("bonk-catalog-{name}-{}", std::process::id())))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn server(manifest_bytes: Vec<u8>, signature: Vec<u8>) -> impl Fn(&str) -> Result<Vec<u8>, String> {
    move |url: &str| {
        Ok(if url.ends_with(".sig") {
            signature.clone()
        } else {
            manifest_bytes.clone()
        })
    }
}

fn ubuntu(icon: &str, icon_sha256: String) -> Family {
    Family {
        id: "ubuntu".to_owned(),
        name: "Ubuntu".to_owned(),
        category: None,
        icon: icon.to_owned(),
        icon_sha256,
        parent: None,
        homepage: None,
        icon_source: None,
        uses: Vec::new(),
        ram_mb: None,
        ram_source: None,
        not_affiliated_with: None,
    }
}
