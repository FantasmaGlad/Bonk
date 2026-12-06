use std::sync::Arc;
use std::time::Duration;

use ureq::Agent;
use ureq::tls::TlsConfig;

use crate::Blocked;

// A mirror that stops sending without closing would otherwise keep a download waiting forever.
const SILENCE: Duration = Duration::from_secs(60);

/// # Errors
/// The route of the process is blocked.
pub fn agent(https_only: bool) -> Result<Agent, Blocked> {
    build(https_only, SILENCE)
}

fn build(https_only: bool, silence: Duration) -> Result<Agent, Blocked> {
    let tls = TlsConfig::builder()
        .root_certs(crate::roots::system())
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    Ok(Agent::config_builder()
        .https_only(https_only)
        .proxy(crate::route::proxy()?)
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_per_read(Some(silence))
        .http_status_as_error(false)
        .user_agent(concat!("bonk/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent())
}

#[cfg(test)]
mod tests;
