// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs;
use std::path::{Path, PathBuf};

use super::*;

struct TempFile(PathBuf);
impl TempFile {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("bonk-config-{}-{label}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir.join("subfolder").join("config.json"))
    }
}
impl Drop for TempFile {
    fn drop(&mut self) {
        if let Some(dir) = self.0.parent().and_then(Path::parent) {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

fn run_action(
    action: &ConfigAction,
    path: &Path,
    vars: &[(String, String)],
) -> Result<String, String> {
    let mut out = Vec::new();
    match run(action, Some(path), vars, &mut out) {
        Ok(()) => Ok(String::from_utf8_lossy(&out).into_owned()),
        Err(ConfigError::Invalid(m)) => Err(m),
        Err(ConfigError::Output(e)) => Err(e.to_string()),
    }
}

#[test]
fn environment_variables() {
    assert_eq!(variable_name("view.show_all"), "BONK_VIEW_SHOW_ALL");
    assert_eq!(variable_name("lang"), "BONK_LANG");
    assert_eq!(variable_name("log.format"), "BONK_LOG_FORMAT");
}

#[test]
fn value_normalization() -> Result<(), String> {
    let bool_key = find_key("view.show_all").ok_or("key")?;
    for yes in ["true", "TRUE", "1", "on", " yes "] {
        assert_eq!(normalize(bool_key, yes)?, "true");
    }
    for no in ["false", "0", "no", "off"] {
        assert_eq!(normalize(bool_key, no)?, "false");
    }
    for unknown in ["maybe", "oui", "non"] {
        assert!(normalize(bool_key, unknown).is_err(), "{unknown}");
    }
    let lang = find_key("lang").ok_or("key")?;
    assert_eq!(normalize(lang, "FR")?, "fr");
    assert_eq!(normalize(lang, "en")?, "en");
    let error = normalize(lang, "de").err().unwrap_or_default();
    assert!(error.contains("values: auto, en, fr"), "{error}");
    Ok(())
}

#[test]
fn priority_variable_file_default() {
    let mut stored = Stored::default();
    stored.values.insert("view.show_all".into(), "true".into());
    stored
        .values
        .insert("view.show_internal".into(), "true".into());
    let vars = vec![("BONK_VIEW_SHOW_INTERNAL".to_owned(), "no".to_owned())];
    let eff = effective(&stored, &vars);
    let get = |k: &str| eff.iter().find(|e| e.key == k).cloned();
    let all = get("view.show_all");
    assert!(all.is_some_and(|e| e.value == "true" && e.origin == Origin::File));
    let internal = get("view.show_internal");
    assert!(internal.is_some_and(|e| e.value == "false"
        && e.origin == Origin::Environment
        && e.variable.as_deref() == Some("BONK_VIEW_SHOW_INTERNAL")));
    let virt = get("view.allow_virtual");
    assert!(virt.is_some_and(|e| e.value == "false" && e.origin == Origin::Default));
    assert_eq!(
        view_defaults(&eff),
        ViewDefaults {
            show_internal: false,
            show_all: true,
            allow_virtual: false,
            offline: false,
            incognito: false,
            notify: true,
            lang: None,
            theme: "auto",
        }
    );
}

#[test]
fn invalid_value_in_the_file_or_environment_is_ignored() {
    let mut stored = Stored::default();
    stored.values.insert("view.show_all".into(), "meh".into());
    let vars = vec![("BONK_LANG".to_owned(), "klingon".to_owned())];
    let eff = effective(&stored, &vars);
    assert!(eff.iter().all(|e| e.origin == Origin::Default));
}

type Vars = [(String, String)];

fn set(key: &str, value: &str, path: &Path) -> Result<String, String> {
    run_action(
        &ConfigAction::Set {
            key: key.into(),
            value: Some(value.into()),
        },
        path,
        &[],
    )
}

fn get(key: &str, path: &Path, vars: &Vars) -> Result<String, String> {
    run_action(&ConfigAction::Get { key: key.into() }, path, vars)
}

fn list(path: &Path, vars: &Vars) -> Result<String, String> {
    run_action(&ConfigAction::List { json: false }, path, vars)
}

fn reset(key: Option<&str>, path: &Path) -> Result<String, String> {
    run_action(
        &ConfigAction::Reset {
            key: key.map(Into::into),
        },
        path,
        &[],
    )
}

#[test]
fn set_get_list_reset_end_to_end() -> Result<(), String> {
    let file = TempFile::new("cycle");
    let path = &file.0;
    let defaults = list(path, &[])?;
    assert!(
        defaults.contains("view.show_all") && defaults.contains("(default)"),
        "{defaults}"
    );
    assert!(!path.exists());

    set("view.show_all", "yes", path)?;
    assert!(path.exists());
    assert_eq!(get("view.show_all", path, &[])?, "true\n");
    let saved = list(path, &[])?;
    assert!(
        saved.contains("view.show_all") && saved.contains("(file)"),
        "{saved}"
    );

    let vars = [("BONK_VIEW_SHOW_ALL".to_owned(), "false".to_owned())];
    assert_eq!(get("view.show_all", path, &vars)?, "false\n");
    assert!(list(path, &vars)?.contains("variable BONK_VIEW_SHOW_ALL"));

    reset(Some("view.show_all"), path)?;
    assert_eq!(get("view.show_all", path, &[])?, "false\n");
    set("log.format", "json", path)?;
    reset(None, path)?;
    assert!(load(path)?.values.is_empty());
    Ok(())
}

#[test]
fn set_refuses_unknown_key_and_invalid_value_without_touching_the_file() -> Result<(), String> {
    let file = TempFile::new("refusal");
    let error = run_action(
        &ConfigAction::Set {
            key: "any.thing".into(),
            value: Some("1".into()),
        },
        &file.0,
        &[],
    )
    .err();
    assert!(error.is_some_and(|e| e.contains("unknown setting") && e.contains("view.show_all")));
    let error = run_action(
        &ConfigAction::Set {
            key: "lang".into(),
            value: Some("de".into()),
        },
        &file.0,
        &[],
    )
    .err();
    assert!(error.is_some_and(|e| e.contains("values: auto, en, fr")));
    assert!(!file.0.exists());
    Ok(())
}

#[test]
fn corrupt_file_reported_and_not_overwritten() -> Result<(), Box<dyn std::error::Error>> {
    let file = TempFile::new("corrupt");
    fs::create_dir_all(file.0.parent().ok_or("parent")?)?;
    fs::write(&file.0, "{ not json")?;
    let error = run_action(&ConfigAction::List { json: false }, &file.0, &[]).err();
    assert!(error.is_some_and(|e| e.contains("unreadable configuration file")));
    assert!(
        run_action(
            &ConfigAction::Set {
                key: "lang".into(),
                value: Some("fr".into())
            },
            &file.0,
            &[]
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&file.0)?, "{ not json");
    Ok(())
}

#[test]
fn list_json_versioned() -> Result<(), Box<dyn std::error::Error>> {
    let file = TempFile::new("json");
    let out = run_action(&ConfigAction::List { json: true }, &file.0, &[])?;
    let value: serde_json::Value = serde_json::from_str(&out)?;
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["settings"].as_array().map(Vec::len), Some(KEYS.len()));
    assert_eq!(value["settings"][0]["origin"], "default");
    Ok(())
}

#[test]
fn default_location() {
    let var = |m: &'static [(&'static str, &'static str)]| {
        move |n: &str| {
            m.iter()
                .find(|(k, _)| *k == n)
                .map(|(_, v)| (*v).to_owned())
        }
    };
    assert_eq!(
        default_path(&var(&[("BONK_CONFIG", "/x/c.json")])),
        Some(PathBuf::from("/x/c.json"))
    );
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        assert_eq!(
            default_path(&var(&[("XDG_CONFIG_HOME", "/cfg")])),
            Some(PathBuf::from("/cfg/bonk/config.json"))
        );
        assert_eq!(
            default_path(&var(&[("HOME", "/home/a")])),
            Some(PathBuf::from("/home/a/.config/bonk/config.json"))
        );
        assert_eq!(default_path(&var(&[])), None);
    }
}

#[test]
fn concurrent_writers_keep_every_change() -> Result<(), String> {
    let file = TempFile::new("concurrent");
    let keys = [
        "view.show_internal",
        "view.show_all",
        "view.allow_virtual",
        "network.offline",
        "network.incognito",
    ];
    std::thread::scope(|scope| {
        for key in keys {
            let path = &file.0;
            scope.spawn(move || {
                for _ in 0..20 {
                    let _ = set(key, "true", path);
                }
            });
        }
    });
    for key in keys {
        assert_eq!(get(key, &file.0, &[])?, "true\n", "{key}");
    }
    Ok(())
}
