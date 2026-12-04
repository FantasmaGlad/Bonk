use std::fmt;

use super::credentials::Credentials;
use super::{ProxyError, Scheme, endpoint};

/// Shown with its password masked; only [`ProxyAddress::secret_url`] carries it, for the HTTP client.
#[derive(Clone, PartialEq, Eq)]
pub struct ProxyAddress {
    scheme: Scheme,
    credentials: Option<Credentials>,
    host: String,
    port: u16,
}

impl ProxyAddress {
    /// # Errors
    /// Missing or refused scheme, path, malformed credentials, host or port.
    pub fn parse(text: &str) -> Result<Self, ProxyError> {
        let (scheme, rest) = text.trim().split_once("://").ok_or(ProxyError::NoScheme)?;
        let scheme = Scheme::parse(scheme)?;
        let authority = rest.strip_suffix('/').unwrap_or(rest);
        if authority.contains(['/', '?', '#']) {
            return Err(ProxyError::Path);
        }
        let (credentials, endpoint) = match authority.rsplit_once('@') {
            Some((userinfo, endpoint)) => (Some(Credentials::parse(userinfo)?), endpoint),
            None => (None, authority),
        };
        let (host, port) = endpoint::parse(endpoint)?;
        Ok(Self {
            scheme,
            credentials,
            host,
            port,
        })
    }

    #[must_use]
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn secret_url(&self) -> String {
        self.url(self.credentials.as_ref().map(Credentials::secret))
    }

    fn url(&self, userinfo: Option<String>) -> String {
        let userinfo = userinfo.map(|u| format!("{u}@")).unwrap_or_default();
        format!("{}://{userinfo}{}:{}", self.scheme, self.host, self.port)
    }
}

impl fmt::Display for ProxyAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.url(self.credentials.as_ref().map(Credentials::shown)))
    }
}

impl fmt::Debug for ProxyAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
