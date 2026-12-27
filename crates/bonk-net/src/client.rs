// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::Arc;
use std::time::Duration;

use ureq::Agent;
use ureq::tls::TlsConfig;

use crate::Blocked;

const SILENCE: Duration = Duration::from_secs(60);

pub fn agent(https_only: bool) -> Result<Agent, Blocked> {
    build(https_only, SILENCE)
}

fn build(https_only: bool, silence: Duration) -> Result<Agent, Blocked> {
    #[expect(
        deprecated,
        reason = "ring has no post-quantum key exchange and leaves rustls 0.24; kept until another provider builds on every target"
    )]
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
