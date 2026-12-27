// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

use ureq::tls::RootCerts;

use super::android::first_store;

const PEM: &str = "-----BEGIN CERTIFICATE-----\nMAA=\n-----END CERTIFICATE-----\n";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("bonk-net-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("scratch directory");
        Self(path)
    }

    fn store(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let store = self.0.join(name);
        fs::create_dir_all(&store).expect("store");
        for (file, text) in files {
            fs::write(store.join(file), text).expect("certificate file");
        }
        store
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_agent_never_uses_a_verifier_that_reaches_the_network() {
    let agent = crate::agent(true).expect("direct route");
    assert!(matches!(
        agent.config().tls_config().root_certs(),
        RootCerts::Specific(_)
    ));
}

#[test]
fn the_system_store_gives_roots() {
    let RootCerts::Specific(roots) = super::system() else {
        panic!("roots of the system expected");
    };
    assert!(!roots.is_empty());
}

#[test]
fn the_first_store_holding_a_certificate_wins_alone() {
    let scratch = Scratch::new("stores");
    let empty = scratch.store("empty", &[("readme", "no certificate")]);
    let module = scratch.store(
        "module",
        &[
            (
                "5ad8a5d6.0",
                &format!("{PEM}Certificate:\n    Data: text dump\n"),
            ),
            ("b0f3e76e.0", PEM),
        ],
    );
    let system = scratch.store("system", &[("older.0", PEM)]);
    let missing = scratch.0.join("missing");
    let stores: [&Path; 4] = [&missing, &empty, &module, &system];
    assert_eq!(first_store(stores).len(), 2);
    assert!(first_store([missing.as_path()]).is_empty());
}
