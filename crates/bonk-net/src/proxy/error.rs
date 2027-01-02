// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt;

use super::address::MAX_ADDRESS;
use super::credentials::MAX_LEN;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyError {
    TooLong,
    NoScheme,
    UnknownScheme,
    ResolvesLocally,
    Socks4,
    Path,
    Host,
    Port,
    Credentials,
    TwoLogins,
    Refused,
    NotLocalTor,
}

impl fmt::Display for ProxyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLong => return write!(f, "proxy address longer than {MAX_ADDRESS} bytes"),
            Self::NoScheme => "proxy address without a scheme: write socks5h://, http:// or https://, then host:port",
            Self::UnknownScheme => "unknown proxy scheme: use socks5h://, http:// or https://",
            Self::ResolvesLocally => {
                "socks5:// resolves names on this machine, outside the proxy: use socks5h://"
            }
            Self::Socks4 => "SOCKS4 carries no password and no name: use socks5h://",
            Self::Path => "a proxy address has no path, query or fragment",
            Self::Host => "proxy host missing or malformed",
            Self::Port => "proxy port missing or not between 1 and 65535",
            Self::Credentials => {
                return write!(
                    f,
                    "proxy user or password malformed, empty or longer than {MAX_LEN} bytes: write user:password@, special characters percent-encoded"
                );
            }
            Self::TwoLogins => "proxy user given both in the address and in the user field",
            Self::Refused => "proxy address refused by the HTTP client",
            Self::NotLocalTor => "Tor runs on this machine: its address is 127.0.0.1 and its port",
        })
    }
}

impl std::error::Error for ProxyError {}
