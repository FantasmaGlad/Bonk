// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod android;
#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock};

use ureq::tls::{Certificate, RootCerts};

pub(crate) fn system() -> RootCerts {
    static ROOTS: OnceLock<Arc<Vec<Certificate<'static>>>> = OnceLock::new();
    RootCerts::Specific(Arc::clone(ROOTS.get_or_init(|| {
        let roots = load();
        if roots.is_empty() {
            log::warn!(target: "bonk::net", "no root certificate found: every https connection will be refused");
        }
        Arc::new(roots)
    })))
}

fn load() -> Vec<Certificate<'static>> {
    let found = rustls_native_certs::load_native_certs();
    if !found.errors.is_empty() {
        log::warn!(target: "bonk::net", unread = found.errors.len(); "some system root certificates were not read");
    }
    let native: Vec<_> = found
        .certs
        .iter()
        .map(|der| Certificate::from_der(der.as_ref()).to_owned())
        .collect();
    if native.is_empty() {
        android::system_roots()
    } else {
        native
    }
}
