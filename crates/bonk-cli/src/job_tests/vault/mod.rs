// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::collections::HashMap;

use ring::digest::{SHA256, digest};
use ring::signature::{Ed25519KeyPair, KeyPair};

use super::*;

mod contents;
mod init;
mod steps;
mod update;

pub(super) const VAULT_DISK: u64 = 256 << 20;
pub(crate) const BASE: &str = "https://catalogue.test/";
pub(crate) const GRUB: &[u8] = b"MZ test grub";
const BIOS_BOOT_PATH: &str = "grub/2.14/bios/boot.img";
const BIOS_CORE_PATH: &str = "grub/2.14/bios/core.img";

fn sha256(bytes: &[u8]) -> String {
    bonk_core::write::hex(digest(&SHA256, bytes).as_ref())
}

pub(crate) fn served_catalog(grub: Option<&[u8]>) -> ServedCatalog {
    served_catalog_for(
        &grub
            .map(|bytes| vec![("x86_64", bytes)])
            .unwrap_or_default(),
    )
}

fn served_catalog_for(images: &[(&str, &[u8])]) -> ServedCatalog {
    served_catalog_with(images, None, "")
}

fn asset(path: &str, bytes: &[u8]) -> String {
    format!(
        r#"{{"path":"{path}","sha256":"{}","size_bytes":{}}}"#,
        sha256(bytes),
        bytes.len()
    )
}

pub(super) fn served_catalog_with(
    images: &[(&str, &[u8])],
    bios: Option<(&[u8], &[u8])>,
    extra: &str,
) -> ServedCatalog {
    let fake = "c".repeat(64);
    let path = |arch: &str| format!("grub/2.14/{arch}.EFI");
    let efi: Vec<String> = images
        .iter()
        .map(|(arch, bytes)| format!(r#""{arch}":{}"#, asset(&path(arch), bytes)))
        .collect();
    let bios_entry = bios.map_or_else(String::new, |(boot, core)| {
        format!(
            r#","bios":{{"boot":{},"core":{}}}"#,
            asset(BIOS_BOOT_PATH, boot),
            asset(BIOS_CORE_PATH, core)
        )
    });
    let entry = if images.is_empty() {
        String::new()
    } else {
        format!(
            r#","grub":{{"version":"2.14","released":"2026-01-14","build":"6e330c761ee82877","efi":{{{}}}{bios_entry},"source":{{"path":"grub/2.14/grub-2.14.tar.xz","sha256":"{fake}","size_bytes":1}},"source_signature":{{"path":"grub/2.14/grub-2.14.tar.xz.sig","sha256":"{fake}","size_bytes":1}}}}"#,
            efi.join(",")
        )
    };
    let mut files = HashMap::new();
    for (arch, bytes) in images {
        files.insert(format!("{BASE}{}", path(arch)), bytes.to_vec());
    }
    if let Some((boot, core)) = bios {
        files.insert(format!("{BASE}{BIOS_BOOT_PATH}"), boot.to_vec());
        files.insert(format!("{BASE}{BIOS_CORE_PATH}"), core.to_vec());
    }
    signed_catalog(
        &format!(r#""families":[],"images":[]{entry}{extra}"#),
        files,
    )
}

pub(crate) fn signed_catalog(fields: &str, mut files: HashMap<String, Vec<u8>>) -> ServedCatalog {
    let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).expect("test key");
    let public: [u8; 32] = pair.public_key().as_ref().try_into().expect("32 bytes");
    let expires = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs()
        + 3600;
    let manifest =
        format!(r#"{{"schema_version":2,"sequence":1,"expires_unix":{expires},{fields}}}"#)
            .into_bytes();
    files.insert(
        format!("{BASE}catalog.json.sig"),
        pair.sign(&manifest).as_ref().to_vec(),
    );
    files.insert(format!("{BASE}catalog.json"), manifest);
    ServedCatalog {
        keys: vec![public],
        files: Rc::new(files),
    }
}

pub(super) fn vault_scenario(grub: Option<&[u8]>, cache: &str) -> (Scenario, TempSource) {
    let mut scenario = Scenario::sized(VAULT_DISK);
    scenario.catalog = served_catalog(grub);
    (scenario, TempSource::path(cache))
}

pub(super) fn init_args<'a>(cache: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "vault",
        "init",
        "usb-a",
        "--yes",
        "--json",
        "--catalog-url",
        BASE,
        "--cache-dir",
        cache,
    ];
    args.extend_from_slice(extra);
    args
}

pub(super) fn iso_file(name: &str, files: &[(&str, u32)]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("bonk-job-{}-{name}", std::process::id()));
    let image = bonk_core::iso9660::testing::image("ARCH_202611", files);
    std::fs::write(&path, image).expect("test ISO");
    path
}
