use std::io::{BufRead, BufReader, Write};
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

/// A listener nothing may reach: every test checks that no direct connection happened.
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
        stored.contains("socks5h://u:hunter2@127.0.0.1:9050"),
        "{stored}"
    );
    let cleared = config_set_from_stdin(&dir, b"\n")?;
    assert!(cleared.status.success());
    assert!(!std::fs::read_to_string(dir.join("config.json"))?.contains("hunter2"));
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
