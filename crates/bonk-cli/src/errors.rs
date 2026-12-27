// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt::Display;
use std::io::{self, Write};

use clap::Args;
use schemars::JsonSchema;
use serde::Serialize;

pub(crate) use bonk_ops::errors::*;

pub(crate) fn report(err: &mut dyn Write, code: Code, message: impl Display) -> u8 {
    let _ = writeln!(err, "bonk: error: {message} [{}]", code.id());
    code.exit()
}

/// Explain an error code
#[derive(Debug, Args)]
// Without it clap would reuse the doc comment above as long help.
#[command(long_about = None)]
pub(crate) struct ExplainArgs {
    /// Code to explain (`E1003`); without a code, list all codes
    code: Option<String>,

    /// JSON output
    #[arg(long)]
    json: bool,
}

#[derive(Serialize, JsonSchema)]
struct EntryJson {
    code: &'static str,
    exit_code: u8,
    title: &'static str,
    causes: &'static [&'static str],
    remedy: &'static str,
}

impl From<&Entry> for EntryJson {
    fn from(entry: &Entry) -> Self {
        Self {
            code: entry.id,
            exit_code: entry.exit,
            title: entry.title,
            causes: entry.causes,
            remedy: entry.remedy,
        }
    }
}

#[derive(Serialize, JsonSchema)]
struct ExplainReport {
    schema_version: u32,
    codes: Vec<EntryJson>,
}

impl ExplainArgs {
    pub(crate) fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
}

pub(crate) fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(ExplainReport)).unwrap_or_default()
}

pub(crate) fn explain_value(code: Option<&str>) -> Option<serde_json::Value> {
    let entries: Vec<EntryJson> = match code {
        Some(code) => vec![EntryJson::from(lookup(code)?)],
        None => CATALOG.iter().map(EntryJson::from).collect(),
    };
    serde_json::to_value(ExplainReport {
        schema_version: 1,
        codes: entries,
    })
    .ok()
}

pub(crate) fn explain(args: &ExplainArgs, out: &mut dyn Write) -> io::Result<bool> {
    let entries: Vec<&Entry> = match &args.code {
        Some(code) => match lookup(code) {
            Some(entry) => vec![entry],
            None => return Ok(false),
        },
        None => CATALOG.iter().collect(),
    };
    if args.json {
        let report = ExplainReport {
            schema_version: 1,
            codes: entries.iter().map(|e| EntryJson::from(*e)).collect(),
        };
        serde_json::to_writer_pretty(&mut *out, &report).map_err(io::Error::from)?;
        return writeln!(out).map(|()| true);
    }
    if args.code.is_none() {
        for entry in entries {
            writeln!(out, "{}  (exit {})  {}", entry.id, entry.exit, entry.title)?;
        }
        return Ok(true);
    }
    for entry in entries {
        writeln!(out, "{}: {}", entry.id, entry.title)?;
        writeln!(out, "Exit code: {}", entry.exit)?;
        writeln!(out, "Likely causes:")?;
        for cause in entry.causes {
            writeln!(out, "  - {cause}")?;
        }
        writeln!(out, "Remedy: {}", entry.remedy)?;
    }
    Ok(true)
}

pub(crate) fn unknown_code_message(text: &str) -> String {
    let ids: Vec<&str> = CATALOG.iter().map(|e| e.id).collect();
    format!("unknown code: '{text}' (codes: {})", ids.join(", "))
}

pub(crate) fn run_explain<O: Write, E: Write>(args: &ExplainArgs, out: &mut O, err: &mut E) -> u8 {
    match explain(args, out) {
        Ok(true) => 0,
        Ok(false) => report(
            err,
            Code::InvalidArgument,
            unknown_code_message(args.code().unwrap_or_default()),
        ),
        Err(error) => report(err, Code::OutputFailed, error),
    }
}

#[cfg(test)]
mod tests {
    use bonk_hal::EnumerateError;

    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn ids_unique_ordered_and_well_formed() {
        let ids: Vec<&str> = CATALOG.iter().map(|e| e.id).collect();
        let unique: BTreeSet<&str> = ids.iter().copied().collect();
        assert_eq!(ids.len(), unique.len(), "duplicate identifier: {ids:?}");
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted, "the catalog follows the order of the numbers");
        for id in ids {
            assert!(
                id.len() == 5 && id.starts_with('E') && id[1..].bytes().all(|b| b.is_ascii_digit()),
                "{id}"
            );
        }
    }

    #[test]
    fn every_code_has_a_complete_entry() {
        for entry in CATALOG {
            assert!(
                !entry.title.is_empty() && !entry.title_fr.is_empty() && !entry.remedy.is_empty(),
                "{}",
                entry.id
            );
            assert!(!entry.causes.is_empty(), "{}", entry.id);
            assert_eq!(entry.code.entry().id, entry.id);
            assert!(
                (1..=6).contains(&entry.exit),
                "{}: exit {}",
                entry.id,
                entry.exit
            );
        }
    }

    #[test]
    fn exit_codes_per_class() {
        assert_eq!(Code::TargetRefused.exit(), 3);
        assert_eq!(Code::IdentityChanged.exit(), 3);
        assert_eq!(Code::VerifyMismatch.exit(), 4);
        assert_eq!(Code::Cancelled.exit(), 5);
        assert_eq!(Code::SourceTooLarge.exit(), 6);
        assert_eq!(Code::ConfirmationRequired.exit(), 2);
        assert_eq!(Code::DiskNotFound.exit(), 1);
    }

    #[test]
    fn code_ends_the_message() {
        let mut err = Vec::new();
        let exit = report(&mut err, Code::DiskNotFound, "disk not found: 'x'");
        assert_eq!(exit, EXIT_RUNTIME_ERROR);
        assert_eq!(
            String::from_utf8_lossy(&err),
            "bonk: error: disk not found: 'x' [E1003]\n"
        );
    }

    #[test]
    fn case_insensitive_search() {
        assert_eq!(lookup("e1003").map(|e| e.id), Some("E1003"));
        assert_eq!(lookup(" E4002 ").map(|e| e.id), Some("E4002"));
        assert!(lookup("E9999").is_none());
    }

    #[test]
    fn explain_a_code_and_the_list() -> io::Result<()> {
        let mut out = Vec::new();
        let args = ExplainArgs {
            code: Some("e2001".to_owned()),
            json: false,
        };
        assert!(explain(&args, &mut out)?);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(
            text.starts_with("E2001: Target refused by the safety filter"),
            "{text}"
        );
        assert!(text.contains("Exit code: 3"), "{text}");
        assert!(text.contains("bonk debug filter"), "{text}");

        let mut list = Vec::new();
        explain(
            &ExplainArgs {
                code: None,
                json: false,
            },
            &mut list,
        )?;
        let text = String::from_utf8_lossy(&list).into_owned();
        assert_eq!(text.lines().count(), CATALOG.len());
        assert!(text.contains("E4002  (exit 4)"), "{text}");

        let mut json = Vec::new();
        explain(
            &ExplainArgs {
                code: Some("E4003".to_owned()),
                json: true,
            },
            &mut json,
        )?;
        let value: serde_json::Value = serde_json::from_slice(&json)?;
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["codes"][0]["exit_code"], 5);
        assert!(!explain(
            &ExplainArgs {
                code: Some("E0".to_owned()),
                json: false
            },
            &mut Vec::new()
        )?);
        Ok(())
    }

    #[test]
    fn enumeration_failure_maps_to_the_right_code() {
        assert_eq!(
            Code::of_enumeration(&EnumerateError::Unsupported { os: "x" }),
            Code::EnumerationUnsupported
        );
        let android = EnumerateError::ThroughTermuxUsb;
        assert_eq!(Code::of_enumeration(&android), Code::EnumerationUnsupported);
        assert!(android.to_string().contains("termux-usb -l"), "{android}");
        let malformed = EnumerateError::Malformed {
            what: "a".into(),
            detail: "b".into(),
        };
        assert_eq!(Code::of_enumeration(&malformed), Code::EnumerationFailed);
    }
}
