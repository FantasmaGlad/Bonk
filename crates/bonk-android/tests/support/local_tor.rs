// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{Error, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub(crate) struct LocalTor {
    replaced: Arc<AtomicBool>,
    found: Arc<AtomicBool>,
}

impl LocalTor {
    pub(crate) fn found(&self) -> bool {
        self.found.load(Ordering::SeqCst)
    }

    pub(crate) fn replace_by_another_program(&self) {
        self.replaced.store(true, Ordering::SeqCst);
    }

    fn answer(&self, mut stream: TcpStream) -> Result<(), Error> {
        stream.set_read_timeout(Some(Duration::from_secs(1)))?;
        let (mut greeting, mut request) = ([0; 3], [0; 16]);
        stream.read_exact(&mut greeting)?;
        stream.write_all(&[5, 0])?;
        stream.read_exact(&mut request)?;
        self.found.store(true, Ordering::SeqCst);
        stream.write_all(if self.replaced.load(Ordering::SeqCst) {
            b"\x05\x07\x00\x01\0\0\0\0\0\0"
        } else {
            b"\x05\x00\x00\x01\xc0\x00\x02\x07\0\0"
        })
    }
}

pub(crate) fn start() -> Result<LocalTor, Error> {
    let listener = (9050..=9059)
        .rev()
        .find_map(|port| TcpListener::bind(("127.0.0.1", port)).ok())
        .ok_or(ErrorKind::AddrInUse)?;
    let tor = LocalTor {
        replaced: Arc::default(),
        found: Arc::default(),
    };
    let served = LocalTor {
        replaced: Arc::clone(&tor.replaced),
        found: Arc::clone(&tor.found),
    };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = served.answer(stream);
        }
    });
    Ok(tor)
}
