// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs;
use std::path::{Path, PathBuf};

use bonk_hal::SourceRead;
use clap::Args;
use serde::Deserialize;

use crate::network::Asked;

#[derive(Debug, Args)]
pub(crate) struct GlobalArgs {
    /// Replay a captured enumeration (`bonk diagnose --capture`) instead of reading this system:
    /// reads, `--dry-run` and `--simulate` only, never a write to a disk
    #[arg(long, value_name = "FILE", global = true)]
    fixture: Option<PathBuf>,

    /// Send all network traffic through this proxy instead of the proxy setting: socks5h://, http://
    /// or https://, user:password@ allowed, such as Tor at socks5h://127.0.0.1:9050. If it cannot be
    /// reached, Bonk fails instead of connecting directly. Keep a password in the setting: other users can read a command line.
    /// Refused when opening the window, whose commands read the setting
    #[arg(long, value_name = "URL", global = true)]
    proxy: Option<String>,

    #[arg(long, global = true, hide = true)]
    proxy_is_tor: bool,

    #[arg(
        long,
        value_name = "BOOL",
        global = true,
        hide = true,
        require_equals = true
    )]
    session_incognito: Option<bool>,
}

impl GlobalArgs {
    pub(crate) fn proxy(&self) -> Asked<'_> {
        Asked {
            address: self.proxy.as_deref(),
            is_tor: self.proxy_is_tor,
        }
    }

    pub(crate) fn session_incognito(&self) -> Option<bool> {
        self.session_incognito
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.fixture.as_deref()
    }
}

#[derive(Deserialize)]
struct Capture {
    reads: Vec<SourceRead>,
}

#[derive(Deserialize)]
struct Document {
    capture: Option<Capture>,
    reads: Option<Vec<SourceRead>>,
}

pub(crate) fn load(path: &Path) -> Result<Vec<SourceRead>, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("{}: could not read: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn parse(text: &str) -> Result<Vec<SourceRead>, String> {
    let document: Document = serde_json::from_str(text)
        .map_err(|e| format!("not a Bonk capture (unreadable JSON: {e})"))?;
    let reads = document
        .capture
        .map(|c| c.reads)
        .or(document.reads)
        .ok_or("no capture in this file (produce the report with `bonk diagnose --capture`)")?;
    if reads.is_empty() {
        return Err("empty capture".to_owned());
    }
    Ok(reads)
}

#[cfg(test)]
mod tests {
    use super::*;

    const READ: &str = r#"{"path":"/proc/swaps","kind":"file","ok":true,"bytes":3,"error":null,"micros":1,"content":"x\n"}"#;

    #[test]
    fn accepts_a_report_and_a_bare_capture() {
        let report = format!(r#"{{"schema_version":1,"capture":{{"reads":[{READ}]}}}}"#);
        assert_eq!(parse(&report).map(|r| r.len()), Ok(1));
        let bare = format!(r#"{{"reads":[{READ}]}}"#);
        assert_eq!(
            parse(&bare).map(|r| r[0].path.clone()),
            Ok("/proc/swaps".to_owned())
        );
    }

    #[test]
    fn refuses_what_is_not_a_capture() {
        assert!(parse("not json").is_err_and(|e| e.contains("unreadable JSON")));
        assert!(parse(r#"{"schema_version":1}"#).is_err_and(|e| e.contains("diagnose --capture")));
        assert!(parse(r#"{"reads":[]}"#).is_err_and(|e| e.contains("empty")));
        assert!(parse(r#"{"reads":[{"path":1}]}"#).is_err());
    }

    #[test]
    fn missing_file() {
        assert!(
            load(Path::new("/does/not/exist.json")).is_err_and(|e| e.contains("could not read"))
        );
    }
}
