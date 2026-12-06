use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Origin {
    Default,
    File,
    Environment,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Effective {
    pub(crate) key: &'static str,
    pub(crate) value: String,
    pub(crate) origin: Origin,
    /// Name of the environment variable that imposes it, when the origin is `environment`.
    pub(crate) variable: Option<String>,
    pub(crate) help: &'static str,
}

pub(crate) fn default_path(var: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(explicit) = var("BONK_CONFIG").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(explicit));
    }
    bonk_hal::paths::config_file(var)
}

/// A valid `BONK_*` variable, else a valid file value, else the default. An invalid value is ignored, never
/// fatal for a read command.
pub(crate) fn effective(stored: &Stored, vars: &[(String, String)]) -> Vec<Effective> {
    KEYS.iter()
        .map(|key| {
            let variable = variable_name(key.name);
            let from_env = vars
                .iter()
                .find(|(name, _)| *name == variable)
                .and_then(|(_, value)| normalize(key, value).ok());
            let from_file = stored
                .values
                .get(key.name)
                .and_then(|value| normalize(key, value).ok());
            let (value, origin, variable) = match (from_env, from_file) {
                (Some(value), _) => (value, Origin::Environment, Some(variable)),
                (None, Some(value)) => (value, Origin::File, None),
                (None, None) => (key.default.to_owned(), Origin::Default, None),
            };
            Effective {
                key: key.name,
                value: shown(key, &value),
                origin,
                variable,
                help: key.help,
            }
        })
        .collect()
}

pub(crate) fn view_defaults(effective: &[Effective]) -> ViewDefaults {
    let on = |name: &str| effective.iter().any(|e| e.key == name && e.value == "true");
    ViewDefaults {
        show_internal: on("view.show_internal"),
        show_all: on("view.show_all"),
        allow_virtual: on("view.allow_virtual"),
        offline: on("network.offline"),
        incognito: on("network.incognito"),
        notify: on("notifications"),
        lang: match value_of(effective, "lang") {
            Some("en") => Some(bonk_hal::Lang::En),
            Some("fr") => Some(bonk_hal::Lang::Fr),
            _ => None,
        },
        theme: match value_of(effective, "theme") {
            Some("light") => "light",
            Some("dark") => "dark",
            _ => "auto",
        },
    }
}

pub(crate) fn value_of<'a>(effective: &'a [Effective], key: &str) -> Option<&'a str> {
    effective
        .iter()
        .find(|e| e.key == key)
        .map(|e| e.value.as_str())
}
