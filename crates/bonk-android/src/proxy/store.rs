use std::path::{Path, PathBuf};
use std::sync::Mutex;

use bonk_net::{ProxyAddress, ProxySetting, Secret};
use bonk_ops::config_file::{self, PROXY, PROXY_PAUSED, ProxyValue, Stored, UpdateError};

use crate::screen::lock;

static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

pub(super) fn open(files: &Path) -> ProxySetting {
    let path = files.join("config.json");
    let stored = config_file::load(&path);
    // The app has no environment of its own: the file alone sets its proxy.
    let setting = setting_of(config_file::proxy_value(
        stored.as_ref().map_err(String::as_str),
        &[],
    ));
    *lock(&FILE) = Some(path);
    setting
}

/// A refused address closes the network rather than letting traffic out directly.
fn setting_of(value: ProxyValue) -> ProxySetting {
    let parsed = |text: &str, saved: fn(ProxyAddress) -> ProxySetting| {
        ProxyAddress::parse(text).map_or_else(
            |error| ProxySetting::Unusable(format!("proxy setting: {error}")),
            saved,
        )
    };
    match value {
        ProxyValue::None => ProxySetting::None,
        ProxyValue::Variable(text) => parsed(&text, ProxySetting::Variable),
        ProxyValue::Saved { text, paused } => parsed(
            &text,
            if paused {
                ProxySetting::Paused
            } else {
                ProxySetting::Saved
            },
        ),
        ProxyValue::Unreadable(reason) => ProxySetting::Unusable(reason),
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

    #[test]
    fn saving_pausing_and_removing_follow_each_other_in_the_file() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("bonk-android-proxy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(open(&dir), ProxySetting::None);
        let socks = "socks5h://u:secret@127.0.0.1:9050";
        save(Some(&Secret::from(socks)))?;
        let text = |name: &str| std::fs::read_to_string(dir.join(name)).map_err(|e| e.to_string());
        assert!(!text("config.json")?.contains("secret"));
        assert_eq!(text("proxy-credentials")?.trim_end(), socks);
        pause(true)?;
        assert!(matches!(open(&dir), ProxySetting::Paused(_)));
        save(Some(&Secret::from(socks)))?;
        assert!(matches!(open(&dir), ProxySetting::Saved(_)));
        save(None)?;
        assert_eq!(open(&dir), ProxySetting::None);
        assert!(!dir.join("proxy-credentials").exists());
        let by_hand =
            |text: &str| std::fs::write(dir.join("config.json"), text).map_err(|e| e.to_string());
        by_hand(r#"{"values":{"proxy":"socks5h://h:9050","network.proxy_paused":"yes"}}"#)?;
        assert!(matches!(open(&dir), ProxySetting::Paused(_)));
        by_hand(r#"{"values":{"proxy":"socks4://h:1"}}"#)?;
        assert!(
            matches!(open(&dir), ProxySetting::Unusable(reason) if reason.starts_with("proxy setting"))
        );
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())
    }
}
