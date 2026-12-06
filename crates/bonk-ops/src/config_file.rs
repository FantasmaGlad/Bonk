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
}
