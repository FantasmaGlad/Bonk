use std::io::Read;

use ureq::http::StatusCode;

use super::{DownloadError, TEXT_LIMIT};

pub(super) fn https_required(url: &str) -> Result<bool, DownloadError> {
    if url.starts_with("https://") {
        return Ok(true);
    }
    // What precedes an `@` is a user name: the host that follows it is the one contacted.
    let host = url.strip_prefix("http://").and_then(|rest| {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        let host = authority
            .rsplit_once(':')
            .map_or(authority, |(host, _)| host);
        (!authority.contains('@')).then_some(host)
    });
    match host {
        Some("127.0.0.1" | "localhost" | "[::1]") => Ok(false),
        _ => Err(DownloadError::Scheme(url.to_owned())),
    }
}

#[must_use]
pub fn is_url(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://")
}

/// # Errors
/// Refused address, status other than 200, network, or text too long.
pub fn fetch_text(url: &str) -> Result<String, DownloadError> {
    String::from_utf8(fetch_bytes(url)?).map_err(|e| DownloadError::Network(format!("{url}: {e}")))
}

/// Manifest, signature, logo.
///
/// # Errors
/// Refused address, status other than 200, network, or file too long.
pub fn fetch_bytes(url: &str) -> Result<Vec<u8>, DownloadError> {
    fetch_limited(url, TEXT_LIMIT)
}

/// Like [`fetch_bytes`], for a file whose size is known in advance, such as one the signed catalog names.
///
/// # Errors
/// Refused address, status other than 200, network, or more than `limit` bytes.
pub fn fetch_limited(url: &str, limit: u64) -> Result<Vec<u8>, DownloadError> {
    let agent = bonk_net::agent(https_required(url)?)?;
    let mut response = agent
        .get(url)
        .call()
        .map_err(|e| DownloadError::Network(format!("{url}: {e}")))?;
    let status = response.status();
    if status != StatusCode::OK {
        return Err(DownloadError::Refused {
            url: url.to_owned(),
            status: status.as_u16(),
        });
    }
    let network = |e: &dyn std::fmt::Display| DownloadError::Network(format!("{url}: {e}"));
    let mut bytes = Vec::new();
    response
        .body_mut()
        .with_config()
        // ureq counts the bytes received, before decompression, and refuses a body that reaches its limit.
        .limit(compressed_bound(limit).saturating_add(1))
        .reader()
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| network(&e))?;
    if bytes.len() as u64 > limit {
        return Err(network(&format!(
            "more than {limit} bytes once decompressed"
        )));
    }
    Ok(bytes)
}

/// Largest gzip stream for `len` bytes: 18 bytes of framing and 5 per stored deflate block of 65535 bytes.
fn compressed_bound(len: u64) -> u64 {
    len.saturating_add(18)
        .saturating_add(len.div_ceil(65_535).max(1).saturating_mul(5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_is_for_this_machine_only() {
        for local in [
            "http://127.0.0.1/x.iso",
            "http://localhost:8080/x.iso",
            "http://[::1]:8080/x.iso",
        ] {
            assert!(matches!(https_required(local), Ok(false)), "{local}");
        }
        for remote in [
            "http://example.org/x.iso",
            "http://127.0.0.1:80@example.org/x.iso",
            "http://localhost@example.org/x.iso",
            "http://127.0.0.1:x@example.org:80/x.iso",
            "ftp://127.0.0.1/x.iso",
        ] {
            assert!(
                matches!(https_required(remote), Err(DownloadError::Scheme(_))),
                "{remote}"
            );
        }
        assert!(matches!(https_required("https://example.org/x"), Ok(true)));
    }
}
