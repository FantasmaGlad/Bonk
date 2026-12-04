use std::fmt;

use super::ProxyError;

/// Both send the destination name to the proxy: behind a proxy, Bonk never resolves a name itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Socks5h,
}

impl Scheme {
    pub(super) fn parse(name: &str) -> Result<Self, ProxyError> {
        match name.to_ascii_lowercase().as_str() {
            "http" => Ok(Self::Http),
            "socks5h" => Ok(Self::Socks5h),
            "socks5" | "socks" => Err(ProxyError::ResolvesLocally),
            "socks4" | "socks4a" => Err(ProxyError::Socks4),
            "https" => Err(ProxyError::TlsToProxy),
            _ => Err(ProxyError::UnknownScheme),
        }
    }
}

impl fmt::Display for Scheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Http => "http",
            Self::Socks5h => "socks5h",
        })
    }
}
