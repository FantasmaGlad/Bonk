use std::net::Ipv6Addr;

use super::ProxyError;

/// `host:port` or `[ipv6]:port`; the port is required.
pub(super) fn parse(endpoint: &str) -> Result<(String, u16), ProxyError> {
    let (host, port) = match endpoint.strip_prefix('[') {
        Some(bracketed) => ipv6(bracketed)?,
        None => {
            let (host, port) = endpoint.rsplit_once(':').ok_or(ProxyError::Port)?;
            if !is_host_name(host) {
                return Err(ProxyError::Host);
            }
            (host.to_ascii_lowercase(), port)
        }
    };
    Ok((host, port_number(port)?))
}

fn ipv6(bracketed: &str) -> Result<(String, &str), ProxyError> {
    let (inner, after) = bracketed.split_once(']').ok_or(ProxyError::Host)?;
    let address: Ipv6Addr = inner.parse().map_err(|_| ProxyError::Host)?;
    let port = after.strip_prefix(':').ok_or(ProxyError::Port)?;
    Ok((format!("[{address}]"), port))
}

/// RFC 1123 labels; an IPv4 address is one too.
fn is_host_name(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn port_number(text: &str) -> Result<u16, ProxyError> {
    if text.is_empty() || text.len() > 5 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ProxyError::Port);
    }
    text.parse()
        .ok()
        .filter(|port| *port != 0)
        .ok_or(ProxyError::Port)
}
