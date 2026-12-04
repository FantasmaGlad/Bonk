use std::fmt;

use super::ProxyError;

/// Kept percent-encoded, as written in the address.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Credentials {
    user: String,
    password: Option<String>,
}

impl Credentials {
    pub(super) fn parse(userinfo: &str) -> Result<Self, ProxyError> {
        let (user, password) = match userinfo.split_once(':') {
            Some((user, password)) => (user, Some(password)),
            None => (userinfo, None),
        };
        if user.is_empty()
            || !is_userinfo(user, false)
            || !password.is_none_or(|p| is_userinfo(p, true))
        {
            return Err(ProxyError::Credentials);
        }
        Ok(Self {
            user: user.to_owned(),
            password: password.map(str::to_owned),
        })
    }

    pub(super) fn secret(&self) -> String {
        match &self.password {
            Some(password) => format!("{}:{password}", self.user),
            None => self.user.clone(),
        }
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
