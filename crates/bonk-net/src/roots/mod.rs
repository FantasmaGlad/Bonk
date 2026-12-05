mod android;
#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock};

use ureq::tls::{Certificate, RootCerts};

/// Verified against these roots alone: unlike the platform verifiers, nothing asks OCSP or CRL servers,
/// which would be reached directly, outside the proxy or Tor.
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

/// An Android app sees none of the stores the native loader knows, so its own stores come next.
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
