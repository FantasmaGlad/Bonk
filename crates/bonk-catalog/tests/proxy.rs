use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

fn fake_socks(server: TcpListener, names: mpsc::Sender<String>) {
    std::thread::spawn(move || {
        while let Ok((mut stream, _)) = server.accept() {
            let _ = exchange(&mut stream, &names);
        }
    });
}

fn exchange(stream: &mut TcpStream, names: &mpsc::Sender<String>) -> std::io::Result<()> {
    let mut greeting = [0u8; 2];
    stream.read_exact(&mut greeting)?;
    let mut methods = vec![0u8; usize::from(greeting[1])];
    stream.read_exact(&mut methods)?;
    stream.write_all(&[5, 0])?;
    let mut request = [0u8; 4];
    stream.read_exact(&mut request)?;
    // RFC 1928 address type 3: the proxy resolves the name, DNS did not go direct.
    if request[3] != 3 {
        let _ = names.send(format!("address of type {}", request[3]));
        return Ok(());
    }
    let mut length = [0u8; 1];
    stream.read_exact(&mut length)?;
    let mut name = vec![0u8; usize::from(length[0])];
    stream.read_exact(&mut name)?;
    let mut port = [0u8; 2];
    stream.read_exact(&mut port)?;
    let _ = names.send(String::from_utf8_lossy(&name).into_owned());
    stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])?;
    let mut http_request = [0u8; 1024];
    let _ = stream.read(&mut http_request)?;
    stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok")
}

fn route(address: &str) -> Result<(), bonk_net::ProxyError> {
    bonk_net::route_through(&bonk_net::ProxyAddress::parse(address)?)
}

#[test]
fn name_goes_through_the_proxy_and_without_a_proxy_nothing_leaves()
-> Result<(), Box<dyn std::error::Error>> {
    let socks = TcpListener::bind("127.0.0.1:0")?;
    let port = socks.local_addr()?.port();
    let (names, received) = mpsc::channel();
    fake_socks(socks, names);
    route(&format!("socks5h://127.0.0.1:{port}"))?;
    let page = bonk_catalog::fetch_text("http://localhost:9/page")?;
    assert_eq!(page, "ok");
    assert_eq!(received.recv_timeout(Duration::from_secs(5))?, "localhost");

    let closed = TcpListener::bind("127.0.0.1:0")?;
    let closed_port = closed.local_addr()?.port();
    drop(closed);
    let direct = TcpListener::bind("127.0.0.1:0")?;
    direct.set_nonblocking(true)?;
    let address = format!("http://localhost:{}/page", direct.local_addr()?.port());
    route(&format!("socks5h://127.0.0.1:{closed_port}"))?;
    assert!(bonk_catalog::fetch_text(&address).is_err());
    assert!(
        direct.accept().is_err(),
        "direct connection despite the proxy"
    );
    Ok(())
}
