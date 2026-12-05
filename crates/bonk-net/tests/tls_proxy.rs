use std::io::Read;
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

fn first_bytes(server: TcpListener, sent: mpsc::Sender<Vec<u8>>) {
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = server.accept() {
            let mut buffer = vec![0u8; 2048];
            let read = stream.read(&mut buffer).unwrap_or(0);
            buffer.truncate(read);
            let _ = sent.send(buffer);
        }
    });
}

#[test]
fn https_proxy_opens_tls_before_any_request_and_fails_closed()
-> Result<(), Box<dyn std::error::Error>> {
    let proxy = TcpListener::bind("127.0.0.1:0")?;
    let port = proxy.local_addr()?.port();
    let (sent, received) = mpsc::channel();
    first_bytes(proxy, sent);
    let address = bonk_net::ProxyAddress::parse(&format!("https://user:hunter2@localhost:{port}"))?;
    bonk_net::route_through(&address)?;

    let result = bonk_net::agent(true)?
        .get("https://catalog.example/catalog.json")
        .call();
    let bytes = received.recv_timeout(Duration::from_secs(5))?;

    assert!(
        result.is_err(),
        "a proxy without a valid certificate was used"
    );
    // RFC 8446 record type 22, handshake: the proxy saw a ClientHello, not a CONNECT line.
    assert_eq!(bytes.first(), Some(&0x16));
    let text = String::from_utf8_lossy(&bytes);
    for clear in [
        "CONNECT",
        "catalog.example",
        "hunter2",
        "Proxy-Authorization",
    ] {
        assert!(!text.contains(clear), "{clear} sent in clear to the proxy");
    }
    assert!(
        text.contains("localhost"),
        "no server name for the proxy certificate"
    );
    Ok(())
}
