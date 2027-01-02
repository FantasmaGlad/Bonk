// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![cfg(unix)]

use std::io::Read;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use bonk_net::Leaving;

#[test]
fn a_stop_ends_the_request_that_waits_for_its_answer() -> Result<(), Box<dyn std::error::Error>> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/", server.local_addr()?);
    let direct = bonk_net::agent(false)?;
    let reading = std::thread::spawn(move || direct.get(url).call().is_ok());
    let (mut stream, _) = server.accept()?;
    assert!(stream.read(&mut [0; 16])? > 0);
    let asked = Instant::now();
    bonk_net::stop(Leaving::ThroughTor);
    assert_eq!(reading.join().ok(), Some(false));
    assert!(asked.elapsed() < Duration::from_secs(20));
    assert_eq!(bonk_net::leaving(), Leaving::Nothing);
    Ok(())
}
