use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

// Tor and Orbot, Tor Browser, then the ports Orbot moves to when 9050 is taken.
const PORTS: [u16; 11] = [
    9050, 9150, 9051, 9052, 9053, 9054, 9055, 9056, 9057, 9058, 9059,
];
const HOST: Ipv4Addr = Ipv4Addr::LOCALHOST;
const PATIENCE: Duration = Duration::from_millis(300);
// RFC 1928: version 5, one method offered, no authentication.
const GREETING: [u8; 3] = [5, 1, 0];
const ACCEPTED: [u8; 2] = [5, 0];

fn speaks_socks5(address: &SocketAddr) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(address, PATIENCE) else {
        return false;
    };
    let mut reply = [0; 2];
    stream.set_read_timeout(Some(PATIENCE)).is_ok()
        && stream.set_write_timeout(Some(PATIENCE)).is_ok()
        && stream.write_all(&GREETING).is_ok()
        && stream.read_exact(&mut reply).is_ok()
        && reply == ACCEPTED
}

fn first_socks(ports: &[u16]) -> Option<SocketAddr> {
    ports
        .iter()
        .map(|port| SocketAddr::from((HOST, *port)))
        .find(speaks_socks5)
}

/// A SOCKS5 answer does not prove it is Tor: the caller offers it, never enables it.
#[must_use]
pub fn detect() -> Option<String> {
    first_socks(&PORTS).map(|address| format!("socks5h://{address}"))
}

/// Where [`detect`] looks, consecutive ports shown as one range.
#[must_use]
pub fn searched() -> String {
    let mut ports = PORTS;
    ports.sort_unstable();
    let mut ranges: Vec<(u16, u16)> = Vec::new();
    for port in ports {
        match ranges.last_mut() {
            Some((_, end)) if *end + 1 == port => *end = port,
            _ => ranges.push((port, port)),
        }
    }
    let shown: Vec<String> = ranges
        .iter()
        .map(|&(first, last)| {
            if first == last {
                first.to_string()
            } else {
                format!("{first}-{last}")
            }
        })
        .collect();
    format!("{HOST} ports {}", shown.join(", "))
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::net::TcpListener;

    use super::*;

    fn server(reply: &'static [u8]) -> io::Result<u16> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut greeting = [0; 3];
                if stream.read_exact(&mut greeting).is_ok() && greeting == GREETING {
                    let _ = stream.write_all(reply);
                }
                let _ = stream.read(&mut [0; 1]);
            }
        });
        Ok(port)
    }

    fn closed() -> io::Result<u16> {
        Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
    }

    #[test]
    fn finds_the_first_port_answering_socks5() -> io::Result<()> {
        let (closed, socks) = (closed()?, server(&ACCEPTED)?);
        assert_eq!(first_socks(&[closed, socks]).map(|a| a.port()), Some(socks));
        Ok(())
    }

    #[test]
    fn an_open_port_that_is_not_socks5_is_not_tor() -> io::Result<()> {
        for reply in [&b""[..], &[5, 0xFF], b"514 Authentication required.\r\n"] {
            assert_eq!(first_socks(&[server(reply)?]), None, "{reply:?}");
        }
        assert_eq!(first_socks(&[closed()?]), None);
        Ok(())
    }

    #[test]
    fn search_text_names_every_probed_port() {
        assert_eq!(searched(), "127.0.0.1 ports 9050-9059, 9150");
    }

    #[test]
    fn looks_where_orbot_moves_when_9050_is_taken() {
        assert!((9050..=9059).all(|port| PORTS.contains(&port)));
        assert!(PORTS.contains(&9150));
    }
}
