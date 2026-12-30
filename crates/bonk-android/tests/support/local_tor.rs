// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{Error, ErrorKind, Read, Write};
use std::net::TcpListener;
use std::time::Duration;

pub(crate) fn start() -> Result<(), Error> {
    let listener = (9050..=9059)
        .rev()
        .find_map(|port| TcpListener::bind(("127.0.0.1", port)).ok())
        .ok_or(ErrorKind::AddrInUse)?;
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let (mut greeting, mut request) = ([0; 3], [0; 16]);
            let _ = stream.read_exact(&mut greeting);
            let _ = stream.write_all(&[5, 0]);
            let _ = stream.read_exact(&mut request);
            let _ = stream.write_all(b"\x05\x00\x00\x01\xc0\x00\x02\x07\0\0");
        }
    });
    Ok(())
}
