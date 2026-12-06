use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use super::build;

#[test]
fn a_body_that_stops_coming_fails_instead_of_waiting() -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    let (release, held) = mpsc::channel::<()>();
    let server = thread::spawn(move || -> std::io::Result<()> {
        let (mut stream, _) = listener.accept()?;
        let mut request = [0; 1024];
        let _ = stream.read(&mut request)?;
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\nfirst bytes")?;
        stream.flush()?;
        // The connection stays open and silent until the client has given up.
        let _ = held.recv();
        Ok(())
    });
    let agent = build(false, Duration::from_millis(300))?;
    let started = Instant::now();
    let mut response = agent.get(format!("http://{address}/image.iso")).call()?;
    let mut body = Vec::new();
    let read = response.body_mut().as_reader().read_to_end(&mut body);
    assert!(read.is_err(), "{read:?}");
    assert_eq!(body, b"first bytes");
    assert!(started.elapsed() < Duration::from_secs(20));
    drop(release);
    server.join().map_err(|_| "server thread panicked")??;
    Ok(())
}
