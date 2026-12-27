// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs;
use std::path::Path;

use ureq::tls::{Certificate, PemItem, parse_pem};

pub(super) fn system_roots() -> Vec<Certificate<'static>> {
    first_store([
        Path::new("/apex/com.android.conscrypt/cacerts"),
        Path::new("/system/etc/security/cacerts"),
    ])
}

pub(super) fn first_store<'a>(
    stores: impl IntoIterator<Item = &'a Path>,
) -> Vec<Certificate<'static>> {
    stores
        .into_iter()
        .map(certificates_in)
        .find(|roots| !roots.is_empty())
        .unwrap_or_default()
}

fn certificates_in(store: &Path) -> Vec<Certificate<'static>> {
    let Ok(entries) = fs::read_dir(store) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| fs::read(entry.path()).ok())
        .flat_map(|bytes| {
            parse_pem(&bytes)
                .filter_map(|item| match item {
                    Ok(PemItem::Certificate(certificate)) => Some(certificate.to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}
