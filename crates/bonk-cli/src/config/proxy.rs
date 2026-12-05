use bonk_net::{ProxyAddress, ProxyError};

use super::*;

/// `BONK_PROXY`, else the file; empty means unset. Strict, unlike the other settings: an invalid value is an
/// error, never skipped in favour of a direct connection.
pub(crate) fn proxy_setting(
    stored: &Stored,
    vars: &[(String, String)],
) -> Result<Option<(ProxyAddress, Origin)>, ProxyError> {
    let variable = variable_name(PROXY);
    let present = |text: &str| {
        Some(text.trim())
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    vars.iter()
        .find(|(name, _)| *name == variable)
        .and_then(|(_, value)| present(value))
        .map(|text| (text, Origin::Environment))
        .or_else(|| {
            let text = stored.values.get(PROXY).and_then(|value| present(value))?;
            Some((text, Origin::File))
        })
        .map(|(text, origin)| ProxyAddress::parse(&text).map(|address| (address, origin)))
        .transpose()
}

pub(crate) fn proxy_paused(stored: &Stored, vars: &[(String, String)]) -> bool {
    value_of(&effective(stored, vars), PROXY_PAUSED) == Some("true")
}
