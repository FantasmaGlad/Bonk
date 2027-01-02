// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::{Disk, FilterOptions};
use serde_json::{Value, json};

use crate::config::{self, ConfigAction, ConfigError};
use crate::errors::{self, Code};
use crate::{capabilities, debug, diagnose, info, list, schema};

use super::method::Method;
use super::params::{
    CatalogParams, ConfigParams, DiagnoseParams, NameParams, TargetParams, ViewParams,
};
use super::protocol::{Failure, disk_not_found, failure, json_error, parse};
use super::{Config, PROTOCOL};

pub(super) fn enumerate(cfg: &Config) -> Result<Vec<Disk>, Failure> {
    (cfg.enumerate)().map_err(|e| failure(Code::of_enumeration(&e), e))
}

pub(super) fn quick(method: Method, params: &Value, cfg: &Config) -> Result<Value, Failure> {
    match method {
        Method::Ping => Ok(json!({"pong": true})),
        Method::Version => Ok(version()),
        Method::Methods => Ok(methods()),
        Method::Explain => explain(params),
        Method::Schema => schema_of(params),
        Method::Capabilities => {
            capabilities::report_value(bonk_hal::platform::current().capabilities())
                .map_err(json_error)
        }
        Method::DiskList => disk_list(params, cfg),
        Method::DiskInfo => disk_info(params, cfg),
        Method::DebugFilter => debug_filter(params, cfg),
        Method::CatalogList => catalog_list(params, cfg),
        Method::Diagnose => diagnose_report(params, cfg),
        Method::ConfigList | Method::ConfigGet | Method::ConfigSet | Method::ConfigReset => {
            config_method(method, params, cfg)
        }
        Method::WatchStart
        | Method::WatchStop
        | Method::Cancel
        | Method::DiskWrite
        | Method::DiskVerify
        | Method::DiskRepairGpt
        | Method::DiskFormat
        | Method::DiscBurn
        | Method::DiscVerify
        | Method::DiscBackup
        | Method::VaultList
        | Method::VaultInit
        | Method::VaultAdd
        | Method::VaultRemove
        | Method::VaultUpdate => unreachable!("handled by `handle`"),
    }
}

fn version() -> Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": PROTOCOL,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    })
}

fn methods() -> Value {
    Value::Array(
        Method::ALL
            .iter()
            .map(|m| json!({"method": m.name(), "about": m.about()}))
            .collect(),
    )
}

fn explain(params: &Value) -> Result<Value, Failure> {
    let p: NameParams = parse(params)?;
    errors::explain_value(p.code.as_deref()).ok_or_else(|| {
        failure(
            Code::InvalidArgument,
            errors::unknown_code_message(p.code.as_deref().unwrap_or_default()),
        )
    })
}

fn schema_of(params: &Value) -> Result<Value, Failure> {
    let p: NameParams = parse(params)?;
    match p.name {
        None => Ok(json!({"schemas": schema::names()})),
        Some(name) => schema::value(&name)
            .ok_or_else(|| failure(Code::InvalidArgument, schema::unknown_message(&name))),
    }
}

fn disk_list(params: &Value, cfg: &Config) -> Result<Value, Failure> {
    let p: ViewParams = parse(params)?;
    let options = cfg.view.widen(FilterOptions {
        show_internal: p.show_internal,
        allow_virtual: p.allow_virtual,
    });
    let drives = list::optical_drives(&(cfg.optical)(), &cfg.catalog);
    list::report_value(
        options,
        p.all || cfg.view.show_all,
        &enumerate(cfg)?,
        &drives,
    )
    .map_err(json_error)
}

fn asked_options(p: &TargetParams) -> FilterOptions {
    FilterOptions {
        show_internal: p.show_internal,
        allow_virtual: p.allow_virtual,
    }
}

fn disk_info(params: &Value, cfg: &Config) -> Result<Value, Failure> {
    let p: TargetParams = parse(params)?;
    info::report_value(
        &p.target,
        cfg.view.widen(asked_options(&p)),
        &enumerate(cfg)?,
    )
    .ok_or_else(|| disk_not_found(&p.target))?
    .map_err(json_error)
}

fn debug_filter(params: &Value, cfg: &Config) -> Result<Value, Failure> {
    let p: TargetParams = parse(params)?;
    debug::filter_value(&p.target, asked_options(&p), &enumerate(cfg)?)
        .ok_or_else(|| disk_not_found(&p.target))?
        .map_err(json_error)
}

fn catalog_list(params: &Value, cfg: &Config) -> Result<Value, Failure> {
    let p: CatalogParams = parse(params)?;
    let support = p
        .target
        .as_deref()
        .map(|target| crate::catalog::support_for(target, &(cfg.optical)(), &*cfg.enumerate))
        .transpose()
        .map_err(|e| failure(e.code, e.message))?;
    crate::catalog::report_value(
        &crate::catalog::Access::default(),
        p.catalog_url.as_deref(),
        p.cache_dir.as_deref(),
        &crate::catalog::Query {
            family: p.family,
            filter: bonk_catalog::search::Query {
                text: p.search.unwrap_or_default(),
                uses: p.uses,
                base: p.category,
                desktop: p.desktop,
                media: p.media,
                arch: p.arch,
                support,
            },
            channel: p.channel,
            sort: p.sort,
        },
    )
    .map_err(|e| failure(e.code, e.message))
}

fn diagnose_report(params: &Value, cfg: &Config) -> Result<Value, Failure> {
    let p: DiagnoseParams = parse(params)?;
    diagnose::report_value(
        p.include_serials,
        &diagnose::Environment::system(),
        &(cfg.enumerate)(),
    )
    .map_err(json_error)
}

pub(super) fn config_method(
    method: Method,
    params: &Value,
    cfg: &Config,
) -> Result<Value, Failure> {
    let p: ConfigParams = parse(params)?;
    let need = |name: &str, value: Option<String>| {
        value.ok_or_else(|| failure(Code::ProtocolError, format!("parameter '{name}' required")))
    };
    let action = match method {
        Method::ConfigList => ConfigAction::List { json: true },
        Method::ConfigGet => ConfigAction::Get {
            key: need("key", p.key)?,
        },
        Method::ConfigSet => ConfigAction::Set {
            key: need("key", p.key)?,
            value: Some(need("value", p.value)?),
        },
        _ => ConfigAction::Reset { key: p.key },
    };
    let mut out = Vec::new();
    match config::run(&action, cfg.config_path.as_deref(), &cfg.vars, &mut out) {
        Ok(()) => {
            let text = String::from_utf8_lossy(&out).into_owned();
            if method == Method::ConfigList {
                serde_json::from_str(&text).map_err(json_error)
            } else {
                Ok(json!({"output": text.trim_end()}))
            }
        }
        Err(ConfigError::Invalid(m)) => Err(failure(Code::ConfigInvalid, m)),
        Err(ConfigError::Output(e)) => Err(failure(Code::OutputFailed, e)),
    }
}
