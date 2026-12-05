use std::fmt;

use super::ProxyError;

/// Each sends the destination name to the proxy: behind a proxy, Bonk never resolves a name itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Http,
    /// CONNECT inside TLS: the proxy certificate is verified like a site's, the login travels encrypted.
    Https,
    Socks5h,
}

impl Scheme {
    pub(super) fn parse(name: &str) -> Result<Self, ProxyError> {
        match name.to_ascii_lowercase().as_str() {
            "http" => Ok(Self::Http),
            "https" => Ok(Self::Https),
            "socks5h" => Ok(Self::Socks5h),
            "socks5" | "socks" => Err(ProxyError::ResolvesLocally),
            "socks4" | "socks4a" => Err(ProxyError::Socks4),
            _ => Err(ProxyError::UnknownScheme),
        }
    }
}

/// The same address with `socks5h://`, when it was written `socks5://` or `socks://`: the one change that
/// keeps names away from this machine's resolver.
#[must_use]
pub fn socks5h_instead(text: &str) -> Option<String> {
    let text = text.trim();
    let (scheme, rest) = text.split_once("://")?;
    matches!(Scheme::parse(scheme), Err(ProxyError::ResolvesLocally))
        .then(|| format!("socks5h://{rest}"))
}

impl fmt::Display for Scheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5h => "socks5h",
        })
    }
}
