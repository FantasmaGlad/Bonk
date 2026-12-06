use std::path::{Path, PathBuf};
use std::sync::Mutex;

use bonk_net::{ProxyAddress, ProxySetting, Secret};
use bonk_ops::config_file::{self, PROXY, PROXY_PAUSED, Stored, UpdateError};

use crate::screen::lock;

static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// In the app's private storage, which its backups leave out: the file may hold a proxy password.
pub(super) fn open(files: &Path) -> ProxySetting {
    let path = files.join("config.json");
    let setting = setting_of(config_file::load(&path));
    *lock(&FILE) = Some(path);
    setting
}

/// Unreadable or refused, the setting closes the network rather than letting traffic out directly.
fn setting_of(stored: Result<Stored, String>) -> ProxySetting {
    let stored = match stored {
        Ok(stored) => stored,
        Err(reason) => {
            return ProxySetting::Unusable(format!(
                "configuration unreadable, so its proxy is unknown ({reason})"
            ));
        }
    };
    let Some(text) = stored
        .values
        .get(PROXY)
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
    else {
        return ProxySetting::None;
    };
    match ProxyAddress::parse(text) {
        Err(error) => ProxySetting::Unusable(format!("proxy setting: {error}")),
        Ok(address) if stored.values.get(PROXY_PAUSED).is_some_and(|v| v == "true") => {
            ProxySetting::Paused(address)
        }
        Ok(address) => ProxySetting::Saved(address),
    }
}

/// Saving or removing the proxy means using it: a pause left over must not hide it.
pub(super) fn save(route: Option<&Secret>) -> Result<(), String> {
    write(|stored| {
        match route {
            Some(route) => stored
                .values
                .insert(PROXY.to_owned(), route.expose().to_owned()),
            None => stored.values.remove(PROXY),
        };
        stored.values.remove(PROXY_PAUSED);
    })
}

pub(super) fn pause(paused: bool) -> Result<(), String> {
    write(|stored| {
        stored
            .values
            .insert(PROXY_PAUSED.to_owned(), paused.to_string());
    })
}

fn write(change: impl FnOnce(&mut Stored)) -> Result<(), String> {
    let path = lock(&FILE)
        .clone()
        .ok_or("the app storage is not known yet")?;
    config_file::update(&path, change).map_err(|error| match error {
        UpdateError::Unreadable(message) => message,
        UpdateError::Io(error) => error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(values: &[(&str, &str)]) -> Result<Stored, String> {
        Ok(Stored {
            version: 1,
            values: values
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        })
    }

    #[test]
    fn the_file_gives_the_setting_and_a_bad_one_closes_the_network() {
        let socks = "socks5h://u:secret@127.0.0.1:9050";
        let address = ProxyAddress::parse(socks).ok();
        assert_eq!(setting_of(stored(&[])), ProxySetting::None);
        assert_eq!(setting_of(stored(&[(PROXY, " ")])), ProxySetting::None);
        assert_eq!(
            Some(setting_of(stored(&[(PROXY, socks)]))),
            address.clone().map(ProxySetting::Saved)
        );
        assert_eq!(
            Some(setting_of(stored(&[
                (PROXY, socks),
                (PROXY_PAUSED, "true")
            ]))),
            address.map(ProxySetting::Paused)
        );
        assert!(matches!(
            setting_of(stored(&[(PROXY, "socks4://127.0.0.1:9050")])),
            ProxySetting::Unusable(_)
        ));
        assert!(matches!(
            setting_of(Err("bad json".to_owned())),
            ProxySetting::Unusable(reason) if reason.contains("bad json")
        ));
    }

    #[test]
    fn saving_pausing_and_removing_follow_each_other_in_the_file() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("bonk-android-proxy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(open(&dir), ProxySetting::None);
        let socks = "socks5h://u:secret@127.0.0.1:9050";
        save(Some(&Secret::from(socks)))?;
        pause(true)?;
        assert!(matches!(open(&dir), ProxySetting::Paused(_)));
        save(Some(&Secret::from(socks)))?;
        assert!(matches!(open(&dir), ProxySetting::Saved(_)));
        save(None)?;
        assert_eq!(open(&dir), ProxySetting::None);
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())
    }
}
