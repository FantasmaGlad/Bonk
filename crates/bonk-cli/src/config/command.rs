use std::fmt;
use std::io::{self, Write};
use std::path::Path;

use bonk_net::Secret;
use clap::Subcommand;
use schemars::JsonSchema;
use serde::Serialize;

use super::*;
use crate::errors::{Code, report};
use crate::startup::Env;

#[derive(Subcommand)]
pub(crate) enum ConfigAction {
    /// List the settings with their effective value and its origin
    List {
        /// JSON output
        #[arg(long)]
        json: bool,
    },
    /// Effective value of a setting
    Get { key: String },
    /// Set a value in the configuration file; without VALUE, one line is read from standard input
    Set { key: String, value: Option<String> },
    /// Restore a setting (or all) to its default value
    Reset { key: Option<String> },
}

impl ConfigAction {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::List { .. } => "list",
            Self::Get { .. } => "get",
            Self::Set { .. } => "set",
            Self::Reset { .. } => "reset",
        }
    }
}

/// The value is never shown: it may hold a proxy password.
impl fmt::Debug for ConfigAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::List { json } => f.debug_struct("List").field("json", json).finish(),
            Self::Get { key } => f.debug_struct("Get").field("key", key).finish(),
            Self::Set { key, .. } => f
                .debug_struct("Set")
                .field("key", key)
                .finish_non_exhaustive(),
            Self::Reset { key } => f.debug_struct("Reset").field("key", key).finish(),
        }
    }
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListReport {
    schema_version: u32,
    /// Configuration file used.
    file: Option<String>,
    settings: Vec<Effective>,
}

pub(crate) fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(ListReport)).unwrap_or_default()
}

pub(super) fn invalid(message: String) -> ConfigError {
    ConfigError::Invalid(message)
}

pub(super) fn key_of(name: &str) -> Result<&'static Key, ConfigError> {
    find_key(name).ok_or_else(|| {
        let names: Vec<&str> = KEYS.iter().map(|k| k.name).collect();
        invalid(format!(
            "unknown setting: '{name}' (settings: {})",
            names.join(", ")
        ))
    })
}

pub(super) fn need_path(path: Option<&Path>) -> Result<&Path, ConfigError> {
    path.ok_or_else(|| {
        invalid("configuration directory not found (BONK_CONFIG variable?)".to_owned())
    })
}

pub(crate) fn run(
    action: &ConfigAction,
    path: Option<&Path>,
    vars: &[(String, String)],
    out: &mut dyn Write,
) -> Result<(), ConfigError> {
    match action {
        ConfigAction::List { json } => list(effective(&read(path)?, vars), path, *json, out),
        ConfigAction::Get { key } => {
            let key = key_of(key)?;
            let settings = effective(&read(path)?, vars);
            writeln!(
                out,
                "{}",
                value_of(&settings, key.name).unwrap_or(key.default)
            )?;
            Ok(())
        }
        ConfigAction::Set { key, value } => {
            let key = key_of(key)?;
            let given = match value {
                Some(text) => Secret::from(text.as_str()),
                None => stdin_value()?,
            };
            let value = normalize(key, given.expose()).map_err(invalid)?;
            let shown = shown(key, &value);
            update(path, |stored| {
                stored.values.insert(key.name.to_owned(), value);
                Ok(())
            })?;
            writeln!(out, "{} = {shown}", key.name)?;
            Ok(())
        }
        ConfigAction::Reset { key } => {
            update(path, |stored| {
                match key {
                    Some(name) => {
                        stored.values.remove(key_of(name)?.name);
                    }
                    None => stored.values.clear(),
                }
                Ok(())
            })?;
            writeln!(out, "Settings restored to their default values.")?;
            Ok(())
        }
    }
}

fn read(path: Option<&Path>) -> Result<Stored, ConfigError> {
    path.map_or_else(|| Ok(Stored::default()), |p| load(p).map_err(invalid))
}

/// Read, change and write under one exclusive lock: two writers never lose each other's change.
fn update(
    path: Option<&Path>,
    change: impl FnOnce(&mut Stored) -> Result<(), ConfigError>,
) -> Result<(), ConfigError> {
    let path = need_path(path)?;
    let _lock = lock(path)?;
    let mut stored = load(path).map_err(invalid)?;
    change(&mut stored)?;
    save(path, &stored)?;
    Ok(())
}

pub(super) fn list(
    settings: Vec<Effective>,
    path: Option<&Path>,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), ConfigError> {
    if json {
        let report = ListReport {
            schema_version: 1,
            file: path.map(|p| p.display().to_string()),
            settings,
        };
        serde_json::to_writer_pretty(&mut *out, &report).map_err(io::Error::from)?;
        writeln!(out)?;
        return Ok(());
    }
    let width = settings.iter().map(|e| e.key.len()).max().unwrap_or(0);
    for e in &settings {
        let origin = match (e.origin, &e.variable) {
            (Origin::Default, _) => "default".to_owned(),
            (Origin::File, _) => "file".to_owned(),
            (Origin::Environment, Some(v)) => format!("variable {v}"),
            (Origin::Environment, None) => "variable".to_owned(),
        };
        writeln!(out, "{:<width$}  {}  ({origin})", e.key, e.value)?;
    }
    Ok(())
}

pub(crate) enum ConfigError {
    Invalid(String),
    Output(io::Error),
}

impl From<io::Error> for ConfigError {
    fn from(error: io::Error) -> Self {
        Self::Output(error)
    }
}

pub(crate) fn run_config<O: Write, E: Write>(
    action: &ConfigAction,
    env: &Env,
    out: &mut O,
    err: &mut E,
) -> u8 {
    log::debug!(target: "bonk::cli", action = action.name(); "command config");
    match run(action, env.config_path.as_deref(), &env.vars, out) {
        Ok(()) => 0,
        Err(ConfigError::Invalid(message)) => report(err, Code::ConfigInvalid, message),
        Err(ConfigError::Output(error)) => report(err, Code::OutputFailed, error),
    }
}
