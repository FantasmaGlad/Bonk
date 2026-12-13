use std::io::{self, Write};

use clap::Args;
use serde_json::Value;

use crate::errors::{Code, report};
use crate::{
    cache, capabilities, catalog, config, debug, diagnose, errors, format, hash, info, list,
    network, serve, transfer, vault,
};

/// Command name and generator of its output schema.
type Entry = (&'static str, fn() -> Value);

pub(crate) fn registry() -> Vec<Entry> {
    vec![
        ("list", list::schema),
        ("info", info::schema),
        ("info-image", transfer::schema_image),
        ("diagnose", diagnose::schema),
        ("explain", errors::schema),
        ("config", config::schema),
        ("network-check", network::schema),
        ("cache", cache::schema),
        ("catalog", catalog::schema),
        ("catalog-download", catalog::download::schema),
        ("debug-filter", debug::schema_filter),
        ("debug-sources", debug::schema_sources),
        ("debug-layout", debug::schema_layout),
        ("write", transfer::schema_write),
        ("write-extract", transfer::schema_write_extract),
        ("write-plan", transfer::schema_plan),
        ("burn", transfer::schema_burn),
        ("verify", transfer::schema_verify),
        ("verify-disc", transfer::schema_verify_disc),
        ("backup", transfer::schema_backup),
        ("backup-disc", transfer::schema_backup_disc),
        ("repair-gpt", transfer::schema_repair),
        ("progress", transfer::schema_progress),
        ("progress-error", transfer::schema_error),
        ("format", format::schema_format),
        ("hash", hash::schema),
        ("capabilities", capabilities::schema_capabilities),
        ("vault-init", vault::schema_init),
        ("vault-list", vault::schema_list),
        ("vault-add", vault::schema_add),
        ("vault-remove", vault::schema_remove),
        ("vault-update", vault::schema_update),
        ("serve-request", serve::schema_request),
        ("serve-response", serve::schema_response),
    ]
}

pub(crate) fn value(name: &str) -> Option<Value> {
    registry()
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, make)| make())
}

pub(crate) fn names() -> Vec<&'static str> {
    registry().iter().map(|(n, _)| *n).collect()
}

/// JSON Schema of a command's output
#[derive(Debug, Args)]
// Without it clap would reuse the doc comment above as long help.
#[command(long_about = None)]
pub(crate) struct SchemaArgs {
    /// Command whose schema is wanted; without a name, list the commands
    name: Option<String>,
}

impl SchemaArgs {
    pub(crate) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

pub(crate) fn run(args: &SchemaArgs, out: &mut dyn Write) -> io::Result<bool> {
    let registry = registry();
    match &args.name {
        None => {
            for (name, _) in &registry {
                writeln!(out, "{name}")?;
            }
            Ok(true)
        }
        Some(name) => {
            let Some((_, make)) = registry.iter().find(|(n, _)| n == name) else {
                return Ok(false);
            };
            serde_json::to_writer_pretty(&mut *out, &make()).map_err(io::Error::from)?;
            writeln!(out)?;
            Ok(true)
        }
    }
}

pub(crate) fn unknown_message(name: &str) -> String {
    let names: Vec<&str> = registry().iter().map(|(n, _)| *n).collect();
    format!("unknown schema: '{name}' (schemas: {})", names.join(", "))
}

pub(crate) fn run_schema<O: Write, E: Write>(args: &SchemaArgs, out: &mut O, err: &mut E) -> u8 {
    match run(args, out) {
        Ok(true) => 0,
        Ok(false) => report(
            err,
            Code::InvalidArgument,
            unknown_message(args.name().unwrap_or_default()),
        ),
        Err(error) => report(err, Code::OutputFailed, error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_schema_describes_a_versioned_object() {
        for (name, make) in registry() {
            let schema = make();
            assert_eq!(schema["type"], "object", "{name}");
            let properties = schema["properties"].as_object();
            // Service envelopes are versioned by the protocol (`ready` event), not by a field: only command
            // outputs carry `schema_version`.
            let key = if name.starts_with("serve-") {
                "id"
            } else {
                "schema_version"
            };
            assert!(
                properties.is_some_and(|p| p.contains_key(key)),
                "{name}: no {key}"
            );
        }
    }

    #[test]
    fn list_schema_describes_the_real_fields() {
        let schema = list::schema();
        let text = schema.to_string();
        for field in [
            "eligibility",
            "partitions",
            "serial",
            "size_bytes",
            "verdict",
        ] {
            assert!(text.contains(field), "{field} missing from the list schema");
        }
    }

    #[test]
    fn list_unknown_and_exit() -> io::Result<()> {
        let mut out = Vec::new();
        assert!(run(&SchemaArgs { name: None }, &mut out)?);
        assert!(
            String::from_utf8_lossy(&out)
                .lines()
                .any(|l| l == "diagnose")
        );
        let mut out = Vec::new();
        assert!(run(
            &SchemaArgs {
                name: Some("info".into())
            },
            &mut out
        )?);
        let value: Value = serde_json::from_slice(&out)?;
        assert_eq!(value["type"], "object");
        assert!(!run(
            &SchemaArgs {
                name: Some("nope".into())
            },
            &mut Vec::new()
        )?);
        assert!(unknown_message("nope").contains("debug-layout"));
        Ok(())
    }
}
