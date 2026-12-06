use std::fmt;

use super::{ProxyError, percent};
use crate::Secret;

// RFC 1929 carries the user and the password in one length byte each.
pub(super) const MAX_LEN: usize = 255;

/// Kept percent-encoded, as written in the address.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Credentials {
    user: String,
    password: Option<Secret>,
}

impl Credentials {
    pub(super) fn parse(userinfo: &str) -> Result<Self, ProxyError> {
        let (user, password) = match userinfo.split_once(':') {
            Some((user, password)) => (user, Some(password)),
            None => (userinfo, None),
        };
        Self::new(user.to_owned(), password.map(Secret::from))
    }

    /// As typed by a person: encoded here, so any character but a control one is accepted.
    pub(super) fn from_plain(user: &str, password: &Secret) -> Result<Self, ProxyError> {
        let has_control = |text: &str| text.chars().any(char::is_control);
        if has_control(user) || has_control(password.expose()) {
            return Err(ProxyError::Credentials);
        }
        let password = (!password.is_empty()).then(|| percent::encode(password.expose()));
        Self::new(percent::encode(user).expose().to_owned(), password)
    }

    fn new(user: String, password: Option<Secret>) -> Result<Self, ProxyError> {
        let valid = is_part(&user, false)
            && password
                .as_ref()
                .is_none_or(|password| is_part(password.expose(), true));
        if !valid {
            return Err(ProxyError::Credentials);
        }
        Ok(Self { user, password })
    }

    pub(super) fn secret(&self) -> Secret {
        let Some(password) = &self.password else {
            return Secret::from(self.user.as_str());
        };
        let mut secret = Secret::new(String::with_capacity(
            self.user.len() + 1 + password.expose().len(),
        ));
        let text = secret.edit();
        text.push_str(&self.user);
        text.push(':');
        text.push_str(password.expose());
        secret
    }

    /// Decoded, as a person typed them; `None` when a part is not UTF-8 once decoded.
    pub(super) fn plain(&self) -> Option<(String, Secret)> {
        let user = percent::decode(&self.user)?.expose().to_owned();
        let password = match &self.password {
            Some(password) => percent::decode(password.expose())?,
            None => Secret::default(),
        };
        Some((user, password))
    }

    pub(super) fn shown(&self) -> String {
        match self.password {
            Some(_) => format!("{}:***", self.user),
            None => self.user.clone(),
        }
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.shown())
    }
}

fn is_part(part: &str, colon: bool) -> bool {
    !part.is_empty() && is_userinfo(part, colon) && percent::decoded_len(part) <= MAX_LEN
}

/// RFC 3986 userinfo: unreserved, sub-delims and well-formed percent escapes; `:` only in the password.
fn is_userinfo(part: &str, colon: bool) -> bool {
    let bytes = part.as_bytes();
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let width = match byte {
            b'%' if bytes
                .get(index + 1..index + 3)
                .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit)) =>
            {
                3
            }
            b'%' => return false,
            b':' if colon => 1,
            b if b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=".contains(&b) => 1,
            _ => return false,
        };
        index += width;
    }
    true
}
