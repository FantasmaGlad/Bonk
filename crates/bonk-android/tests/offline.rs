// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![cfg(any(target_os = "linux", target_os = "android"))]

use std::io::Read;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use bonk_android::screen::dispatch;
use serde_json::{Value, json};

fn page_after(message: &Value) -> Result<Value, serde_json::Error> {
    let answer: Value = serde_json::from_str(&dispatch(&message.to_string()))?;
    Ok(answer["state"]["settings"].clone())
}

#[test]
fn offline_stops_the_read_on_its_way_then_says_so() -> Result<(), Box<dyn std::error::Error>> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let logo = format!("http://{}/icons/debian.png", server.local_addr()?);
    let _ = page_after(&json!({"type": "settings", "action": "open"}))?;
    let reading = std::thread::spawn(move || bonk_catalog::fetch_bytes(&logo).is_ok());
    let (mut stream, _) = server.accept()?;
    assert!(stream.read(&mut [0; 16])? > 0);
    let switched = Instant::now();
    let offline = json!({"type": "settings", "action": "offline", "value": "true"});
    let shown = page_after(&offline)?;
    let note = |page: &Value| page["offline_note"].as_str().unwrap_or_default().to_owned();
    assert!(note(&shown).contains("going offline"), "{shown}");
    assert_eq!(reading.join().ok(), Some(false));
    assert!(switched.elapsed() < Duration::from_secs(20));
    let ended = page_after(&json!({"type": "clock"}))?;
    assert!(note(&ended).starts_with("Never connect"), "{ended}");
    Ok(())
}
