// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use ureq::unversioned::transport::{ConnectionDetails, Connector};

use crate::{ProxyAddress, ProxyError};

const PORTS: [u16; 11] = [
    9050, 9150, 9051, 9052, 9053, 9054, 9055, 9056, 9057, 9058, 9059,
];
const HOST: Ipv4Addr = Ipv4Addr::LOCALHOST;
const SEARCH: Duration = Duration::from_millis(300);
const PROOF: Duration = Duration::from_secs(3);
const GREETING: [u8; 3] = [5, 1, 0];
const ACCEPTED: [u8; 2] = [5, 0];
const RESOLVE: [u8; 16] = *b"\x05\xf0\x00\x03\x09192.0.2.7\x00\x00";
const RESOLVED: [u8; 8] = [5, 0, 0, 1, 192, 0, 2, 7];

fn answers<const N: usize>(stream: &mut TcpStream, request: &[u8], expected: [u8; N]) -> bool {
    let mut reply = [0; N];
    stream.write_all(request).is_ok() && stream.read_exact(&mut reply).is_ok() && reply == expected
}

fn is_tor(address: &SocketAddr, patience: Duration) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(address, patience) else {
        return false;
    };
    let relay = stream.set_read_timeout(Some(patience)).is_ok()
        && stream.set_write_timeout(Some(patience)).is_ok()
        && answers(&mut stream, &GREETING, ACCEPTED);
    let tor = relay && answers(&mut stream, &RESOLVE, RESOLVED);
    if relay && !tor {
        log::debug!(target: "bonk::net", address:% = address; "SOCKS5 relay without the RESOLVE command of Tor: not used as Tor");
    }
    tor
}

fn first_tor(ports: &[u16]) -> Option<SocketAddr> {
    ports
        .iter()
        .map(|port| SocketAddr::from((HOST, *port)))
        .find(|address| is_tor(address, SEARCH))
}

#[derive(Debug, Clone)]
pub(crate) struct Proof(SocketAddr);

impl Proof {
    pub(crate) fn of(address: &ProxyAddress) -> Result<Self, ProxyError> {
        address
            .host()
            .parse()
            .ok()
            .filter(IpAddr::is_loopback)
            .map(|host| Self(SocketAddr::new(host, address.port())))
            .ok_or(ProxyError::NotLocalTor)
    }
}

impl Connector for Proof {
    type Out = ();

    fn connect(
        &self,
        _: &ConnectionDetails<'_>,
        chained: Option<()>,
    ) -> Result<Option<()>, ureq::Error> {
        if is_tor(&self.0, PROOF) {
            return Ok(chained);
        }
        log::warn!(target: "bonk::net", address:% = self.0; "Tor no longer answers: nothing sent");
        Err(io::Error::other(format!("Tor no longer answers on {}", self.0)).into())
    }
}

#[must_use]
pub fn detect() -> Option<String> {
    first_tor(&PORTS).map(|address| format!("socks5h://{address}"))
}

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
    use std::net::TcpListener;

    use super::*;

    fn relay(greeting: &'static [u8], reply: &'static [u8]) -> io::Result<u16> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut asked = [0; 3];
                if stream.read_exact(&mut asked).is_ok() && asked == GREETING {
                    let _ = stream.write_all(greeting);
                }
                let mut request = [0; 16];
                if stream.read_exact(&mut request).is_ok()
                    && request == *b"\x05\xf0\x00\x03\x09192.0.2.7\x00\x00"
                {
                    let _ = stream.write_all(reply);
                }
            }
        });
        Ok(port)
    }

    fn closed() -> io::Result<u16> {
        Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
    }

    #[test]
    fn finds_the_first_port_resolving_like_tor() -> io::Result<()> {
        let ordinary = relay(&ACCEPTED, b"\x05\x07\x00\x01\0\0\0\0\0\0")?;
        let tor = relay(&ACCEPTED, b"\x05\x00\x00\x01\xc0\x00\x02\x07\0\0")?;
        let found = first_tor(&[closed()?, ordinary, tor]);
        assert_eq!(found.map(|a| a.port()), Some(tor));
        Ok(())
    }

    #[test]
    fn a_relay_without_the_resolve_of_tor_is_not_tor() -> io::Result<()> {
        for reply in [
            &b""[..],
            b"\x05\x07\x00\x01\0\0\0\0\0\0",
            b"\x05\x00\x00\x01\0\0\0\0\0\0",
            b"\x05\x00\x00\x01\x7f\x00\x00\x01\0\0",
        ] {
            assert_eq!(first_tor(&[relay(&ACCEPTED, reply)?]), None, "{reply:?}");
        }
        Ok(())
    }

    #[test]
    fn an_open_port_that_is_not_socks5_is_not_tor() -> io::Result<()> {
        for reply in [&b""[..], &[5, 0xFF], b"514 Authentication required.\r\n"] {
            assert_eq!(first_tor(&[relay(reply, b"")?]), None, "{reply:?}");
        }
        assert_eq!(first_tor(&[closed()?]), None);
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
