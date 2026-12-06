use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const PROXY: &str = "proxy";
pub const PROXY_PAUSED: &str = "network.proxy_paused";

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
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("{}: unreadable configuration file: {e}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Stored::default()),
        Err(e) => Err(format!("{}: could not read: {e}", path.display())),
    }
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

/// In one step (temporary file, then rename): a cut never leaves a half-written file. Private to its owner: it
/// may hold a proxy password.
///
/// # Errors
/// The folder, the temporary file or the rename fails.
pub fn save(path: &Path, stored: &Stored) -> io::Result<()> {
    let fail = |e: io::Error| {
        io::Error::new(
            e.kind(),
            format!("{}: could not write: {e}", path.display()),
        )
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(fail)?;
    }
    let tmp = path.with_extension("json.tmp");
    match fs::remove_file(&tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(fail(e)),
        _ => {}
    }
    let mut file = bonk_hal::private_file::create_private(&tmp).map_err(fail)?;
    let body = serde_json::to_string_pretty(&Stored {
        version: 1,
        values: stored.values.clone(),
    })
    .map_err(io::Error::other)?;
    writeln!(file, "{body}").map_err(fail)?;
    file.sync_all().map_err(fail)?;
    fs::rename(&tmp, path).map_err(fail)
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
