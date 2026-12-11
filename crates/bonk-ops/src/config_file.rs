use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const PROXY: &str = "proxy";
pub const PROXY_PAUSED: &str = "network.proxy_paused";
const PROXY_CREDENTIALS: &str = "proxy-credentials";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stored {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

#[derive(Debug)]
pub enum UpdateError {
    Unreadable(String),
    Io(io::Error),
}

/// # Errors
/// The file exists but cannot be read or parsed; a missing file is the default.
pub fn load(path: &Path) -> Result<Stored, String> {
    let Some(text) = read(path)? else {
        return Ok(Stored::default());
    };
    let mut stored: Stored = serde_json::from_str(&text)
        .map_err(|e| format!("{}: unreadable configuration file: {e}", path.display()))?;
    let credentials = read(&credentials_path(path))?;
    if let Some(with_login) = credentials.as_deref().map(str::trim)
        && let Some(address) = stored.values.get_mut(PROXY)
        && without_login(with_login).as_deref() == Some(address.trim())
    {
        with_login.clone_into(address);
    }
    Ok(stored)
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: could not read: {e}", path.display())),
    }
}

fn credentials_path(path: &Path) -> PathBuf {
    path.with_file_name(PROXY_CREDENTIALS)
}

fn without_login(address: &str) -> Option<String> {
    let (scheme, rest) = address.split_once("://")?;
    let (_, endpoint) = rest.rsplit_once('@')?;
    Some(format!("{scheme}://{endpoint}"))
}

/// # Errors
/// The folder or the lock file cannot be created.
pub fn lock(path: &Path) -> io::Result<fs::File> {
    let lock = path.with_extension("lock");
    let fail =
        |e: io::Error| io::Error::new(e.kind(), format!("{}: could not lock: {e}", lock.display()));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(fail)?;
    }
    bonk_hal::private_file::lock_exclusive(&lock).map_err(fail)
}

/// # Errors
/// The folder, the temporary file or the rename fails.
pub fn save(path: &Path, stored: &Stored) -> io::Result<()> {
    let mut values = stored.values.clone();
    let with_login = values.get_mut(PROXY).and_then(|address| {
        let bare = without_login(address)?;
        Some(std::mem::replace(address, bare))
    });
    let credentials = credentials_path(path);
    match with_login {
        Some(with_login) => write_private(&credentials, &with_login)?,
        None => remove(&credentials)?,
    }
    let body =
        serde_json::to_string_pretty(&Stored { version: 1, values }).map_err(io::Error::other)?;
    write_private(path, &body)
}

fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let fail = |e: io::Error| {
        io::Error::new(
            e.kind(),
            format!("{}: could not write: {e}", path.display()),
        )
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(fail)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    remove(&tmp)?;
    let mut file = bonk_hal::private_file::create_private(&tmp).map_err(fail)?;
    writeln!(file, "{text}").map_err(fail)?;
    file.sync_all().map_err(fail)?;
    fs::rename(&tmp, path).map_err(fail)
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(io::Error::new(
            e.kind(),
            format!("{}: could not remove: {e}", path.display()),
        )),
        _ => Ok(()),
    }
}

/// Read, change and write under one exclusive lock: two writers never lose each other's change.
///
/// # Errors
/// The file cannot be read, locked or written; an unreadable file is left as it is.
pub fn update(path: &Path, change: impl FnOnce(&mut Stored)) -> Result<(), UpdateError> {
    let _lock = lock(path).map_err(UpdateError::Io)?;
    let mut stored = load(path).map_err(UpdateError::Unreadable)?;
    change(&mut stored);
    save(path, &stored).map_err(UpdateError::Io)
}

#[must_use]
pub fn variable_name(key: &str) -> String {
    format!("BONK_{}", key.replace('.', "_").to_uppercase())
}

#[must_use]
pub fn flag(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().as_str() {
        "true" | "1" | "oui" | "yes" | "on" => Some(true),
        "false" | "0" | "non" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// Where the proxy comes from, before its address is parsed: each interface refuses a bad one its own way,
/// never by going direct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyValue {
    None,
    /// `BONK_PROXY`, which outranks the file and its pause.
    Variable(String),
    Saved {
        text: String,
        paused: bool,
    },
    /// The file cannot be read, so its proxy is unknown: the network stays closed.
    Unreadable(String),
}

/// `BONK_PROXY`, else the saved proxy, which waits while paused; empty means unset.
#[must_use]
pub fn proxy_value(stored: Result<&Stored, &str>, vars: &[(String, String)]) -> ProxyValue {
    let present = |text: &str| {
        Some(text.trim())
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let variable = |key: &str| {
        let name = variable_name(key);
        vars.iter()
            .find(|(found, _)| *found == name)
            .map(|(_, value)| value.as_str())
    };
    if let Some(text) = variable(PROXY).and_then(present) {
        return ProxyValue::Variable(text);
    }
    let stored = match stored {
        Ok(stored) => stored,
        Err(reason) => {
            return ProxyValue::Unreadable(format!(
                "configuration unreadable, so its proxy is unknown ({reason})"
            ));
        }
    };
    let Some(text) = stored.values.get(PROXY).and_then(|text| present(text)) else {
        return ProxyValue::None;
    };
    let paused = variable(PROXY_PAUSED)
        .and_then(flag)
        .or_else(|| stored.values.get(PROXY_PAUSED).and_then(|text| flag(text)))
        .unwrap_or(false);
    ProxyValue::Saved { text, paused }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_keeps_the_other_values_and_a_missing_file_is_empty() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("bonk-ops-config-{}", std::process::id()));
        let path = dir.join("config.json");
        assert_eq!(load(&path)?, Stored::default());
        let set = |key: &'static str, value: &'static str| {
            move |stored: &mut Stored| {
                stored.values.insert(key.to_owned(), value.to_owned());
            }
        };
        update(&path, set(PROXY, "socks5h://127.0.0.1:9050")).map_err(|e| format!("{e:?}"))?;
        update(&path, set(PROXY_PAUSED, "true")).map_err(|e| format!("{e:?}"))?;
        let stored = load(&path)?;
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(stored.version, 1);
        assert_eq!(stored.values.len(), 2);
        assert_eq!(stored.values[PROXY], "socks5h://127.0.0.1:9050");
        Ok(())
    }

    #[test]
    fn a_proxy_login_is_kept_apart_and_follows_its_address() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("bonk-ops-login-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        let credentials = dir.join("proxy-credentials");
        let text = |path: &Path| fs::read_to_string(path).map_err(|e| e.to_string());
        let by_hand = |text: &str| fs::write(&path, text).map_err(|e| e.to_string());
        let proxy = |stored: Stored| stored.values.get(PROXY).cloned();
        let change = |change: fn(&mut Stored)| update(&path, change).map_err(|e| format!("{e:?}"));
        let with_login = "socks5h://u:secret@127.0.0.1:9050";

        change(|stored| {
            let proxy = "socks5h://u:secret@127.0.0.1:9050".to_owned();
            stored.values.insert(PROXY.to_owned(), proxy);
        })?;
        assert!(text(&path)?.contains(r#""proxy": "socks5h://127.0.0.1:9050""#));
        assert!(!text(&path)?.contains("secret"));
        assert_eq!(text(&credentials)?, format!("{with_login}\n"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| fs::metadata(path).map(|data| data.permissions().mode());
            assert_eq!(
                mode(&credentials).map_err(|e| e.to_string())? & 0o777,
                0o600
            );
        }
        assert_eq!(proxy(load(&path)?).as_deref(), Some(with_login));

        by_hand(r#"{"values":{"proxy":"socks5h://127.0.0.1:9150"}}"#)?;
        assert_eq!(
            proxy(load(&path)?).as_deref(),
            Some("socks5h://127.0.0.1:9150")
        );

        by_hand(r#"{"values":{"proxy":"http://old:secret@h:1"}}"#)?;
        assert_eq!(
            proxy(load(&path)?).as_deref(),
            Some("http://old:secret@h:1")
        );
        change(|stored| {
            stored
                .values
                .insert(PROXY_PAUSED.to_owned(), "true".to_owned());
        })?;
        assert!(!text(&path)?.contains("secret"));
        assert_eq!(text(&credentials)?, "http://old:secret@h:1\n");
        assert_eq!(
            proxy(load(&path)?).as_deref(),
            Some("http://old:secret@h:1")
        );

        change(|stored| {
            stored.values.remove(PROXY);
        })?;
        assert!(!credentials.exists());
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())
    }

    #[test]
    fn variable_then_file_and_a_pause_holds_only_the_saved_proxy() {
        let pairs = |values: &[(&str, &str)]| -> Vec<(String, String)> {
            values
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect()
        };
        let file = |values: &[(&str, &str)]| Stored {
            version: 1,
            values: pairs(values).into_iter().collect(),
        };
        let saved = |paused| ProxyValue::Saved {
            text: "http://h:1".to_owned(),
            paused,
        };
        let proxy = (PROXY, "http://h:1");
        let variable = ("BONK_PROXY", "socks5h://t:9050");
        for (stored, vars, expected) in [
            (file(&[]), pairs(&[]), ProxyValue::None),
            (
                file(&[(PROXY, " ")]),
                pairs(&[("BONK_PROXY", " ")]),
                ProxyValue::None,
            ),
            (file(&[proxy]), pairs(&[]), saved(false)),
            (
                file(&[proxy, (PROXY_PAUSED, "yes")]),
                pairs(&[]),
                saved(true),
            ),
            (
                file(&[proxy, (PROXY_PAUSED, "true")]),
                pairs(&[("BONK_NETWORK_PROXY_PAUSED", "false")]),
                saved(false),
            ),
            (
                file(&[proxy]),
                pairs(&[("BONK_NETWORK_PROXY_PAUSED", "on")]),
                saved(true),
            ),
            (
                file(&[proxy, (PROXY_PAUSED, "true")]),
                pairs(&[variable]),
                ProxyValue::Variable(variable.1.to_owned()),
            ),
        ] {
            assert_eq!(
                proxy_value(Ok(&stored), &vars),
                expected,
                "{stored:?} {vars:?}"
            );
        }
        assert_eq!(
            proxy_value(Err("bad json"), &pairs(&[variable])),
            ProxyValue::Variable(variable.1.to_owned())
        );
        assert!(matches!(
            proxy_value(Err("bad json"), &[]),
            ProxyValue::Unreadable(reason) if reason.contains("bad json")
        ));
    }
}
