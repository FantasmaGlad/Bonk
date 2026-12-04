use std::sync::{PoisonError, RwLock};

use ureq::Proxy;

static PROXY: RwLock<Option<Proxy>> = RwLock::new(None);

/// `socks5h://` only: any other scheme resolves names outside the proxy, and the anonymity Tor promises would
/// be false. An unreachable proxy is an error, never a direct connection.
///
/// # Errors
/// Malformed address, or a scheme other than `socks5h://`.
pub fn set_proxy(url: &str) -> Result<(), String> {
    if !url.starts_with("socks5h://") {
        return Err(format!("{url}: only socks5h:// is accepted"));
    }
    let proxy = Proxy::new(url).map_err(|e| format!("{url}: {e}"))?;
    *PROXY.write().unwrap_or_else(PoisonError::into_inner) = Some(proxy);
    Ok(())
}

pub(crate) fn proxy() -> Option<Proxy> {
    PROXY.read().unwrap_or_else(PoisonError::into_inner).clone()
}
