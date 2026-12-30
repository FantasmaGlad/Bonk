// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::ops::Deref;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use ureq::Agent;
use ureq::tls::TlsConfig;
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{Connector, DefaultConnector};

use crate::Blocked;
use crate::route::Exit;

const SILENCE: Duration = Duration::from_secs(60);

static OUTSIDE_TOR: Mutex<Vec<Weak<Agent>>> = Mutex::new(Vec::new());

#[derive(Debug, Clone)]
pub struct Client(Arc<Agent>);

impl Deref for Client {
    type Target = Agent;

    fn deref(&self) -> &Agent {
        &self.0
    }
}

impl Client {
    fn outside_tor(agent: Agent) -> Self {
        let client = Self(Arc::new(agent));
        let mut alive = OUTSIDE_TOR.lock().unwrap_or_else(PoisonError::into_inner);
        alive.retain(|other| other.strong_count() > 0);
        alive.push(Arc::downgrade(&client.0));
        client
    }
}

#[must_use]
pub fn outside_tor() -> bool {
    OUTSIDE_TOR
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|client| client.strong_count() > 0)
}

pub fn stop_outside_tor() {
    let alive: Vec<Arc<Agent>> = OUTSIDE_TOR
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    for agent in alive {
        Agent::clone(&agent).shutdown();
    }
}

pub fn agent(https_only: bool) -> Result<Client, Blocked> {
    build(https_only, SILENCE)
}

fn build(https_only: bool, silence: Duration) -> Result<Client, Blocked> {
    #[expect(
        deprecated,
        reason = "ring has no post-quantum key exchange and leaves rustls 0.24; kept until another provider builds on every target"
    )]
    let tls = TlsConfig::builder()
        .root_certs(crate::roots::system())
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    let config = Agent::config_builder()
        .https_only(https_only)
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_per_read(Some(silence))
        .http_status_as_error(false)
        .user_agent(concat!("bonk/", env!("CARGO_PKG_VERSION")));
    crate::route::leave(|exit| match exit {
        Exit::OutsideTor(proxy) => {
            Client::outside_tor(config.proxy(proxy.cloned()).build().new_agent())
        }
        Exit::Tor(proxy, proof) => Client(Arc::new(Agent::with_parts(
            config.proxy(Some(proxy.clone())).build(),
            proof.clone().chain(DefaultConnector::default()),
            DefaultResolver::default(),
        ))),
    })
}

#[cfg(test)]
mod tests;
