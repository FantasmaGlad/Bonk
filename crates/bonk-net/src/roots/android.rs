use std::fs;
use std::path::Path;

use ureq::tls::{Certificate, PemItem, parse_pem};

pub(super) fn system_roots() -> Vec<Certificate<'static>> {
    // The Conscrypt module, updated apart from the system since Android 14, then the system image.
    first_store([
        Path::new("/apex/com.android.conscrypt/cacerts"),
        Path::new("/system/etc/security/cacerts"),
    ])
}

/// The first store holding any certificate: an older store may still list a root since distrusted.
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
