use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

fn fake_connect_proxy(server: TcpListener, heads: mpsc::Sender<Vec<String>>) {
    std::thread::spawn(move || {
        while let Ok((stream, _)) = server.accept() {
            let mut reader = BufReader::new(stream);
            let head: Vec<String> = (&mut reader)
                .lines()
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
                .collect();
            let _ = heads.send(head);
            let mut stream = reader.into_inner();
            let _ = stream.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n");
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok");
        }
    });
}

#[test]
fn connect_proxy_receives_the_name_and_the_credentials() -> Result<(), Box<dyn std::error::Error>> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let port = server.local_addr()?.port();
    let (heads, received) = mpsc::channel();
    fake_connect_proxy(server, heads);
    let address = bonk_net::ProxyAddress::parse(&format!("http://user:p%40ss@127.0.0.1:{port}"))?;
    bonk_net::route_through(&address)?;
    assert_eq!(bonk_catalog::fetch_text("http://localhost:9/page")?, "ok");
    let head = received.recv_timeout(Duration::from_secs(5))?;
    assert_eq!(
        head.first().map(String::as_str),
        Some("CONNECT localhost:9 HTTP/1.1")
    );
    // Base64 of user:p@ss: the escape is decoded once, by the HTTP client.
    assert!(
        head.iter()
            .any(|line| line == "Proxy-Authorization: Basic dXNlcjpwQHNz"),
        "{head:?}"
    );
    Ok(())
}
