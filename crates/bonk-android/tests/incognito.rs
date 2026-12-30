// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![cfg(any(target_os = "linux", target_os = "android"))]

use std::io::Read;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use bonk_android::screen::dispatch;
use serde_json::{Value, json};

#[path = "support/local_tor.rs"]
mod local_tor;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn sent(message: &Value) -> Result<Value, serde_json::Error> {
    serde_json::from_str(&dispatch(&message.to_string()))
}

fn reads_the_catalog(answer: &Value) -> bool {
    let effects = answer["effects"].as_array();
    effects.is_some_and(|effects| effects.contains(&json!({"do": "catalog"})))
}

#[test]
fn a_logo_on_its_way_directly_is_stopped_before_incognito_is_announced() -> Outcome {
    let tor = local_tor::start()?;
    let server = TcpListener::bind("127.0.0.1:0")?;
    let logo = format!("http://{}/icons/debian.png", server.local_addr()?);
    assert_eq!(
        sent(&json!({"type": "tick"}))?["state"]["incognito"]["available"],
        true
    );
    let opened = sent(&json!({"type": "catalog", "action": "open"}))?;
    assert!(reads_the_catalog(&opened));

    let address = logo.clone();
    let direct = std::thread::spawn(move || bonk_catalog::fetch_bytes(&address).is_ok());
    let (mut stream, _) = server.accept()?;
    assert!(stream.read(&mut [0; 16])? > 0);
    let switched = Instant::now();
    let asked = sent(&json!({"type": "incognito"}))?;
    let shown = &asked["state"]["incognito"];
    assert_eq!(shown["on"], false);
    assert!(
        shown["note"]
            .as_str()
            .is_some_and(|note| note.contains("closing what was opened outside Tor"))
    );
    assert_eq!(direct.join().ok(), Some(false));
    assert!(switched.elapsed() < Duration::from_secs(20));

    let ended = sent(&json!({"type": "clock"}))?;
    assert_eq!(ended["state"]["incognito"]["on"], true);
    assert!(reads_the_catalog(&ended));
    server.set_nonblocking(true)?;
    assert!(bonk_catalog::fetch_bytes(&logo).is_err());
    assert!(server.accept().is_err(), "a logo left outside Tor");

    if !tor.found() {
        eprintln!("another Tor of this machine answered first: its proof is not tried");
        return Ok(());
    }
    tor.replace_by_another_program();
    let refused = bonk_catalog::fetch_bytes(&logo).err();
    let refused = refused.map(|error| error.to_string()).unwrap_or_default();
    assert!(refused.contains("Tor no longer answers"), "{refused}");
    Ok(())
}
