// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Write};

use bonk_hal::platform::{Capability, Missing};
use bonk_ops::job::{self, Deps};
use clap::Args;
use schemars::JsonSchema;
use serde::Serialize;

use crate::errors::{Code, report};

/// What this host allows, and why not the rest
#[derive(Debug, Args)]
#[command(long_about = None)]
pub(crate) struct CapabilitiesArgs {
    /// Result as JSON
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct CapabilitiesReport {
    schema_version: u32,
    os: &'static str,
    arch: &'static str,
    capabilities: Vec<Capability>,
}

pub(crate) fn schema_capabilities() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(CapabilitiesReport)).unwrap_or_default()
}

fn with_tor(mut capabilities: Vec<Capability>) -> Vec<Capability> {
    capabilities.push(Capability {
        name: "proxy.tor".to_owned(),
        available: false,
        missing: None,
        detail: Some(format!("no Tor listening on {}", bonk_net::tor::searched())),
    });
    if let Some(address) = bonk_net::tor::detect()
        && let Some(tor) = capabilities.last_mut()
    {
        tor.available = true;
        tor.detail = Some(format!("use it with --proxy {address}"));
    }
    capabilities
}

pub(crate) fn report_value(capabilities: Vec<Capability>) -> serde_json::Result<serde_json::Value> {
    let capabilities = with_tor(capabilities);
    serde_json::to_value(CapabilitiesReport {
        schema_version: job::SCHEMA_VERSION,
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        capabilities,
    })
}

fn reason(missing: Option<Missing>) -> &'static str {
    match missing {
        Some(Missing::MissingTool) => "tool missing",
        Some(Missing::OsUnsupported) => "not supported",
        Some(Missing::NoPermission) => "permission denied",
        None => "not available",
    }
}

fn write_capabilities(
    args: &CapabilitiesArgs,
    capabilities: Vec<Capability>,
    out: &mut dyn Write,
) -> io::Result<()> {
    if args.json {
        let value = report_value(capabilities).map_err(io::Error::from)?;
        serde_json::to_writer_pretty(&mut *out, &value).map_err(io::Error::from)?;
        return writeln!(out);
    }
    for capability in with_tor(capabilities) {
        if capability.available {
            writeln!(out, "{:<14} yes", capability.name)?;
        } else {
            writeln!(
                out,
                "{:<14} no: {} ({})",
                capability.name,
                reason(capability.missing),
                capability.detail.unwrap_or_default()
            )?;
        }
    }
    Ok(())
}

pub(crate) fn run_capabilities(
    args: &CapabilitiesArgs,
    deps: &Deps<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match write_capabilities(args, (deps.io.capabilities)(), out) {
        Ok(()) => 0,
        Err(error) => report(err, Code::OutputFailed, error),
    }
}
