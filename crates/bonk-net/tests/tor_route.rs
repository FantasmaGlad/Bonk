// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

type Outcome = Result<(), Box<dyn std::error::Error>>;

#[derive(Default)]
struct Relay {
    tor: AtomicBool,
    carried: AtomicUsize,
}

fn serve(relay: &Relay, mut stream: TcpStream) -> io::Result<()> {
    let mut greeting = [0; 3];
    stream.read_exact(&mut greeting)?;
    stream.write_all(&[5, 0])?;
    let mut request = [0; 5];
    stream.read_exact(&mut request)?;
    let mut target = vec![0; usize::from(request[4]) + 2];
    stream.read_exact(&mut target)?;
    if request[1] == 0xf0 {
        return stream.write_all(if relay.tor.load(Ordering::SeqCst) {
            b"\x05\x00\x00\x01\xc0\x00\x02\x07\0\0"
        } else {
            b"\x05\x07\x00\x01\0\0\0\0\0\0"
        });
    }
    relay.carried.fetch_add(1, Ordering::SeqCst);
    stream.write_all(b"\x05\x00\x00\x01\0\0\0\0\0\0")?;
    let _ = stream.read(&mut [0; 2048])?;
    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
}

fn relay() -> io::Result<(Arc<Relay>, bonk_net::ProxyAddress)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("socks5h://{}", listener.local_addr()?);
    let relay = Arc::new(Relay::default());
    let shared = Arc::clone(&relay);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = serve(&shared, stream);
        }
    });
    let address = bonk_net::ProxyAddress::parse(&address).map_err(io::Error::other)?;
    Ok((relay, address))
}

fn silent() -> io::Result<(TcpListener, String)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/", listener.local_addr()?);
    Ok((listener, url))
}

#[test]
fn each_connection_proves_tor_and_what_leaves_outside_it_stops_for_real() -> Outcome {
    let (relay, address) = relay()?;
    bonk_net::route_through_tor(&address)?;
    let client = bonk_net::agent(false)?;
    assert!(!bonk_net::outside_tor());
    let read = || client.get("http://catalog.example/").call();
    relay.tor.store(true, Ordering::SeqCst);
    assert_eq!(read()?.status().as_u16(), 200);
    assert_eq!(relay.carried.load(Ordering::SeqCst), 1);
    relay.tor.store(false, Ordering::SeqCst);
    let refused = read().err().map(|error| error.to_string());
    assert!(
        refused.is_some_and(|error| error.contains("Tor no longer answers")),
        "another program took the port"
    );
    assert_eq!(relay.carried.load(Ordering::SeqCst), 1);
    let elsewhere = bonk_net::ProxyAddress::parse("socks5h://192.0.2.1:9050")?;
    assert!(bonk_net::route_through_tor(&elsewhere).is_err());

    bonk_net::route_direct();
    let (server, url) = silent()?;
    let direct = bonk_net::agent(false)?;
    let copy = direct.clone();
    let reading = std::thread::spawn(move || copy.get(url).call().is_ok());
    let (mut stream, _) = server.accept()?;
    assert!(stream.read(&mut [0; 16])? > 0);
    bonk_net::block("waiting for Tor");
    assert!(
        bonk_net::outside_tor(),
        "a closed route ends nothing by itself"
    );
    let asked = Instant::now();
    bonk_net::stop_outside_tor();
    assert_eq!(reading.join().ok(), Some(false));
    assert!(asked.elapsed() < Duration::from_secs(20));
    assert!(bonk_net::outside_tor(), "one owner is left");
    assert!(direct.get("http://127.0.0.1:1/").call().is_err());
    drop(direct);
    assert!(!bonk_net::outside_tor());
    let tried = bonk_net::through(&address, || {
        let client = bonk_net::agent(false);
        (client.is_ok(), bonk_net::outside_tor())
    })?;
    assert_eq!(tried, (true, true));
    Ok(())
}
