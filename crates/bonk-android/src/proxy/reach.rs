use std::sync::Mutex;
use std::time::{Duration, Instant};

use bonk_catalog::manifest::{DEFAULT_BASE, SIGNATURE};
use bonk_net::{ProxyAddress, Secret};
use serde_json::json;

use crate::screen::lock;

/// `Some(None)`: the route in use; `Some(Some(_))`: an address typed, not saved.
static ASKED: Mutex<Option<Option<Secret>>> = Mutex::new(None);

pub(super) fn prepare(route: Option<Secret>) {
    *lock(&ASKED) = Some(route);
}

/// On a thread of the app, the message the screen reads: the catalog signature fetched each time, as
/// `bonk network check` does.
pub(crate) fn tested() -> String {
    let outcome = match lock(&ASKED).take() {
        Some(route) => reach(route.as_ref(), &format!("{DEFAULT_BASE}{SIGNATURE}")),
        None => Err("no test asked".to_owned()),
    };
    match outcome {
        Ok(elapsed) => json!({
            "type": "proxy_tested",
            "ms": u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
        }),
        Err(error) => json!({"type": "proxy_tested", "error": error}),
    }
    .to_string()
}

/// A typed address serves this thread alone: the downloads running keep the route in use.
fn reach(route: Option<&Secret>, url: &str) -> Result<Duration, String> {
    let started = Instant::now();
    let fetched = match route {
        Some(route) => {
            let address = ProxyAddress::parse(route.expose()).map_err(|e| e.to_string())?;
            bonk_net::through(&address, || bonk_catalog::fetch_bytes(url))
                .map_err(|e| e.to_string())?
        }
        None => bonk_catalog::fetch_bytes(url),
    };
    fetched
        .map(|_| started.elapsed())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn served() -> std::io::Result<(String, Arc<AtomicUsize>)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let asked = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&asked);
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                counted.fetch_add(1, Ordering::SeqCst);
                let mut request = [0; 2048];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nsig",
                );
            }
        });
        Ok((format!("http://{address}/{SIGNATURE}"), asked))
    }

    #[test]
    fn a_dead_proxy_fails_without_a_direct_connection() -> std::io::Result<()> {
        let (url, asked) = served()?;
        assert!(reach(None, &url).is_ok());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        let dead = Secret::from("socks5h://127.0.0.1:1");
        assert!(reach(Some(&dead), &url).is_err());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        Ok(())
    }
}
