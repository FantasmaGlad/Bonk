use std::fmt::{self, Write};

use super::credentials::Credentials;
use super::{ProxyError, Scheme, endpoint};
use crate::Secret;

pub(super) const MAX_ADDRESS: usize = 2048;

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
    /// Too long, missing or refused scheme, path, malformed credentials, host or port.
    pub fn parse(text: &str) -> Result<Self, ProxyError> {
        let text = text.trim();
        if text.len() > MAX_ADDRESS {
            return Err(ProxyError::TooLong);
        }
        let (scheme, rest) = text.split_once("://").ok_or(ProxyError::NoScheme)?;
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

    /// The address, then a user and a password as a person types them; empty fields add nothing.
    ///
    /// # Errors
    /// Those of [`Self::parse`], a user given twice, a control character or an over-long field.
    pub fn with_login(address: &str, user: &str, password: &Secret) -> Result<Self, ProxyError> {
        let mut parsed = Self::parse(address)?;
        if user.is_empty() && password.is_empty() {
            return Ok(parsed);
        }
        if parsed.credentials.is_some() {
            return Err(ProxyError::TwoLogins);
        }
        parsed.credentials = Some(Credentials::from_plain(user, password)?);
        Ok(parsed)
    }

    /// The three fields a person edits: the address without its login, the user and the password,
    /// decoded. `None` when the login is not UTF-8 once decoded.
    #[must_use]
    pub fn login_fields(&self) -> Option<(String, String, Secret)> {
        let bare = Self {
            credentials: None,
            ..self.clone()
        }
        .to_string();
        let (user, password) = match &self.credentials {
            Some(credentials) => credentials.plain()?,
            None => (String::new(), Secret::default()),
        };
        Some((bare, user, password))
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

    /// The only form that carries the password.
    #[must_use]
    pub fn secret_url(&self) -> Secret {
        let userinfo = self.credentials.as_ref().map(Credentials::secret);
        let length = userinfo.as_ref().map_or(0, |u| u.expose().len());
        let mut url = Secret::new(String::with_capacity(length + self.host.len() + 24));
        self.write_url(url.edit(), userinfo.as_ref().map(Secret::expose));
        url
    }

    fn write_url(&self, out: &mut String, userinfo: Option<&str>) {
        let _ = write!(out, "{}://", self.scheme);
        if let Some(userinfo) = userinfo {
            out.push_str(userinfo);
            out.push('@');
        }
        let _ = write!(out, "{}:{}", self.host, self.port);
    }
}

impl fmt::Display for ProxyAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = String::new();
        let userinfo = self.credentials.as_ref().map(Credentials::shown);
        self.write_url(&mut shown, userinfo.as_deref());
        f.write_str(&shown)
    }
}

impl fmt::Debug for ProxyAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
