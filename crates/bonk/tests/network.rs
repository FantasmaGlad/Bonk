// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::mpsc;
use std::time::Duration;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn scratch(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("bonk-network-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn direct_target() -> std::io::Result<(TcpListener, String)> {
    let direct = TcpListener::bind("127.0.0.1:0")?;
    direct.set_nonblocking(true)?;
    let base = format!("http://localhost:{}/", direct.local_addr()?.port());
    Ok((direct, base))
}

fn catalog_list(
    dir: &Path,
    config: &str,
    base: &str,
    proxy: Option<&str>,
) -> std::io::Result<Output> {
    std::fs::write(dir.join("config.json"), config)?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_bonk"));
    command
        .args(["catalog", "list", "--cache-dir"])
        .arg(dir.join("cache"))
        .env("BONK_CONFIG", dir.join("config.json"))
        .env("BONK_CATALOG_URL", base)
        .env_remove("BONK_PROXY");
    if let Some(proxy) = proxy {
        command.env("BONK_PROXY", proxy);
    }
    command.output()
}

fn fake_connect_proxy() -> std::io::Result<(u16, mpsc::Receiver<String>)> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let port = server.local_addr()?.port();
    let (lines, received) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok((stream, _)) = server.accept() {
            let mut reader = BufReader::new(stream);
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            let _ = lines.send(first.trim_end().to_owned());
            let _ = reader
                .into_inner()
                .write_all(b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\n\r\n");
        }
    });
    Ok((port, received))
}

#[test]
fn the_proxy_setting_carries_the_catalog_request() -> Outcome {
    let dir = scratch("setting")?;
    let (direct, base) = direct_target()?;
    let (port, received) = fake_connect_proxy()?;
    let config =
        format!(r#"{{"version":1,"values":{{"proxy":"http://u:secret@127.0.0.1:{port}"}}}}"#);
    let output = catalog_list(&dir, &config, &base, None)?;
    let target = base.trim_start_matches("http://").trim_end_matches('/');
    assert_eq!(
        received.recv_timeout(Duration::from_secs(10))?,
        format!("CONNECT {target} HTTP/1.1")
    );
    assert!(
        direct.accept().is_err(),
        "direct connection despite the proxy"
    );
    assert!(!String::from_utf8_lossy(&output.stderr).contains("secret"));
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn an_unreadable_configuration_closes_the_network() -> Outcome {
    let dir = scratch("unreadable")?;
    let (direct, base) = direct_target()?;
    let output = catalog_list(&dir, "{", &base, None)?;
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("network closed"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        direct.accept().is_err(),
        "direct connection with an unknown route"
    );
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn a_refused_proxy_variable_stops_before_any_connection() -> Outcome {
    let dir = scratch("refused")?;
    let (direct, base) = direct_target()?;
    let output = catalog_list(&dir, "{}", &base, Some("socks5://u:secret@127.0.0.1:1"))?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        stderr.contains("socks5h://") && !stderr.contains("secret"),
        "{stderr}"
    );
    assert!(direct.accept().is_err());
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

fn config_set_from_stdin(dir: &Path, line: &[u8]) -> std::io::Result<Output> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_bonk"))
        .args(["-vv", "config", "set", "proxy"])
        .env("BONK_CONFIG", dir.join("config.json"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(line)?;
    }
    child.wait_with_output()
}

#[test]
fn a_proxy_read_from_standard_input_is_stored_and_never_shown() -> Outcome {
    let dir = scratch("stdin")?;
    let output = config_set_from_stdin(&dir, b"socks5h://u:hunter2@127.0.0.1:9050\n")?;
    let (stdout, stderr) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(output.status.success(), "{stderr}");
    assert!(
        stdout.contains("proxy = socks5h://u:***@127.0.0.1:9050"),
        "{stdout}"
    );
    assert!(
        !stdout.contains("hunter2") && !stderr.contains("hunter2"),
        "{stderr}"
    );
    let stored = std::fs::read_to_string(dir.join("config.json"))?;
    assert!(
        stored.contains("socks5h://127.0.0.1:9050") && !stored.contains("hunter2"),
        "{stored}"
    );
    let credentials = dir.join("proxy-credentials");
    assert_eq!(
        std::fs::read_to_string(&credentials)?.trim_end(),
        "socks5h://u:hunter2@127.0.0.1:9050"
    );
    let cleared = config_set_from_stdin(&dir, b"\n")?;
    assert!(cleared.status.success());
    assert!(!credentials.exists());
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

fn network_check(dir: &Path, base: &str, proxy: Option<&str>) -> std::io::Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bonk"));
    command
        .args(["network", "check"])
        .env("BONK_CONFIG", dir.join("config.json"))
        .env("BONK_CATALOG_URL", base)
        .env_remove("BONK_PROXY");
    if let Some(proxy) = proxy {
        command.env("BONK_PROXY", proxy);
    }
    command.output()
}

fn signature_server() -> std::io::Result<(String, mpsc::Receiver<String>)> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://127.0.0.1:{}/", server.local_addr()?.port());
    let (lines, received) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok((stream, _)) = server.accept() {
            let mut reader = BufReader::new(stream);
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            let mut header = String::new();
            while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                header.clear();
            }
            let _ = lines.send(first.trim_end().to_owned());
            let _ = reader
                .into_inner()
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\nsign");
        }
    });
    Ok((base, received))
}

#[test]
fn network_check_reaches_the_catalog_signature_directly() -> Outcome {
    let dir = scratch("check-direct")?;
    let (base, received) = signature_server()?;
    let output = network_check(&dir, &base, None)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{}", common_stderr(&output));
    assert_eq!(
        stdout,
        format!("route: direct\nreached: {base}catalog.json.sig\n")
    );
    assert_eq!(
        received.recv_timeout(Duration::from_secs(10))?,
        "GET /catalog.json.sig HTTP/1.1"
    );
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn network_check_through_a_refusing_proxy_fails_without_going_direct() -> Outcome {
    let dir = scratch("check-proxy")?;
    let (direct, base) = direct_target()?;
    let (port, received) = fake_connect_proxy()?;
    let proxy = format!("http://u:secret@127.0.0.1:{port}");
    let output = network_check(&dir, &base, Some(&proxy))?;
    let (stdout, stderr) = (
        String::from_utf8_lossy(&output.stdout),
        common_stderr(&output),
    );
    assert_eq!(output.status.code(), Some(6), "{stderr}");
    assert_eq!(
        stdout,
        format!("route: proxy http://u:***@127.0.0.1:{port} (variable BONK_PROXY)\n")
    );
    assert!(
        stderr.starts_with("bonk: error: catalog server not reached: ")
            && stderr.contains("[E3010]"),
        "{stderr}"
    );
    assert!(
        !stdout.contains("secret") && !stderr.contains("secret"),
        "{stderr}"
    );
    assert!(
        received
            .recv_timeout(Duration::from_secs(10))?
            .starts_with("CONNECT ")
    );
    assert!(
        direct.accept().is_err(),
        "direct connection despite the proxy"
    );
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

fn socks_relay_without_tor() -> std::io::Result<(u16, mpsc::Receiver<u8>)> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let port = server.local_addr()?.port();
    let (commands, received) = mpsc::channel();
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let (mut greeting, mut request) = ([0; 3], [0; 5]);
            let _ = stream.read_exact(&mut greeting);
            let _ = stream.write_all(&[5, 0]);
            let _ = stream.read_exact(&mut request);
            let _ = commands.send(request[1]);
            let _ = stream.write_all(b"\x05\x07\x00\x01\0\0\0\0\0\0");
        }
    });
    Ok((port, received))
}

#[test]
fn a_relay_named_tor_carries_nothing_before_it_proves_it() -> Outcome {
    const RESOLVE: u8 = 0xf0;
    let dir = scratch("not-tor")?;
    let (direct, base) = direct_target()?;
    let (port, commands) = socks_relay_without_tor()?;
    let output = Command::new(env!("CARGO_BIN_EXE_bonk"))
        .args(["catalog", "list", "--json", "--proxy-is-tor", "--proxy"])
        .arg(format!("socks5h://127.0.0.1:{port}"))
        .arg("--cache-dir")
        .arg(dir.join("cache"))
        .env("BONK_CONFIG", dir.join("config.json"))
        .env("BONK_CATALOG_URL", &base)
        .env_remove("BONK_PROXY")
        .output()?;
    let stderr = common_stderr(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("Tor no longer answers"), "{stderr}");
    let received: Vec<u8> = commands.try_iter().collect();
    assert!(!received.is_empty() && received.iter().all(|command| *command == RESOLVE));
    assert!(direct.accept().is_err());
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

fn common_stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_refused_catalog_is_asked_again_around_the_caches() -> Outcome {
    let dir = scratch("reread")?;
    let server = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://127.0.0.1:{}/", server.local_addr()?.port());
    let (requests, received) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok((stream, _)) = server.accept() {
            let mut reader = BufReader::new(stream);
            let (mut head, mut line) = (String::new(), String::new());
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                head.push_str(&line.to_ascii_lowercase());
                line.clear();
            }
            let _ = requests.send(head.contains("cache-control: no-cache"));
            let _ = reader.into_inner().write_all(
                b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\nconnection: close\r\n\r\nfake",
            );
        }
    });
    let output = catalog_list(&dir, "{}", &base, None)?;
    assert!(!output.status.success());
    assert!(common_stderr(&output).contains("signature"));
    let around: Vec<bool> = received.try_iter().collect();
    assert_eq!(around, [false, false, true, true]);
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
