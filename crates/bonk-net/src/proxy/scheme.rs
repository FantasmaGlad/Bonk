// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt;

use super::ProxyError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Http,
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
