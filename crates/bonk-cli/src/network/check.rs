// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Write};

use bonk_catalog::Caches;
use bonk_catalog::manifest::{MANIFEST_LIMIT, SIGNATURE};
use clap::Subcommand;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Origin, Route};
use crate::catalog::FetchFn;
use crate::errors::{Code, report};

#[derive(Debug, Subcommand)]
pub(crate) enum NetworkAction {
    /// Reach the catalog server through the route every command takes, and show that route
    Check {
        /// JSON output
        #[arg(long)]
        json: bool,
    },
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Shown {
    Direct,
    /// The saved proxy, kept unused; the password, if any, is masked.
    Paused {
        address: String,
    },
    /// The password, if any, is masked.
    Proxy {
        address: String,
        origin: &'static str,
    },
    Closed {
        reason: String,
    },
}

#[derive(Serialize, JsonSchema)]
struct CheckReport {
    schema_version: u32,
    route: Shown,
    /// Catalog signature, fetched each time: the saved copy never stands in for the network.
    url: String,
    reached: bool,
    error: Option<String>,
}

pub(crate) fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(CheckReport)).unwrap_or_default()
}

pub(crate) fn run(
    action: &NetworkAction,
    route: &Route,
    base: &str,
    fetch: &FetchFn,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let NetworkAction::Check { json } = action;
    let url = format!("{base}{SIGNATURE}");
    let error = fetch(&url, MANIFEST_LIMIT, Caches::Allowed).err();
    let checked = CheckReport {
        schema_version: 1,
        route: shown(route),
        reached: error.is_none(),
        error,
        url,
    };
    let written = if *json {
        serde_json::to_writer_pretty(&mut *out, &checked)
            .map_err(io::Error::from)
            .and_then(|()| writeln!(out))
    } else {
        write_text(&checked, out)
    };
    if let Err(error) = written {
        return report(err, Code::OutputFailed, error);
    }
    match &checked.error {
        None => 0,
        Some(error) => report(
            err,
            Code::NetworkUnreachable,
            format!("catalog server not reached: {error}"),
        ),
    }
}

fn shown(route: &Route) -> Shown {
    match route {
        Route::Direct => Shown::Direct,
        Route::Paused(address) => Shown::Paused {
            address: address.to_string(),
        },
        Route::Through(address, origin) => Shown::Proxy {
            address: address.to_string(),
            origin: match origin {
                Origin::Option => "option --proxy",
                Origin::Variable => "variable BONK_PROXY",
                Origin::File => "configuration file",
            },
        },
        Route::Blocked(reason) => Shown::Closed {
            reason: reason.clone(),
        },
    }
}

fn write_text(checked: &CheckReport, out: &mut dyn Write) -> io::Result<()> {
    match &checked.route {
        Shown::Direct => writeln!(out, "route: direct")?,
        Shown::Paused { address } => writeln!(out, "route: direct, proxy {address} paused")?,
        Shown::Proxy { address, origin } => writeln!(out, "route: proxy {address} ({origin})")?,
        Shown::Closed { reason } => writeln!(out, "route: closed, {reason}")?,
    }
    if checked.reached {
        writeln!(out, "reached: {}", checked.url)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use bonk_net::ProxyAddress;

    use super::*;

    fn check(route: &Route, fetched: Result<Vec<u8>, String>) -> (u8, String, String) {
        let fetch: FetchFn = Box::new(move |_, _, _| fetched.clone());
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(
            &NetworkAction::Check { json: false },
            route,
            "https://catalog.test/",
            &fetch,
            &mut out,
            &mut err,
        );
        let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        (code, text(out), text(err))
    }

    #[test]
    fn shows_the_route_then_whether_the_catalog_answered() -> Result<(), bonk_net::ProxyError> {
        let proxy = Route::Through(
            ProxyAddress::parse("socks5h://u:secret@127.0.0.1:9050")?,
            Origin::Variable,
        );
        let (code, out, _) = check(&proxy, Ok(vec![0; 64]));
        assert_eq!(code, 0);
        assert_eq!(
            out,
            "route: proxy socks5h://u:***@127.0.0.1:9050 (variable BONK_PROXY)\n\
             reached: https://catalog.test/catalog.json.sig\n"
        );
        let (code, out, err) = check(&Route::Direct, Err("connection refused".to_owned()));
        assert_eq!(code, Code::NetworkUnreachable.exit());
        assert_eq!(out, "route: direct\n");
        assert!(
            err.contains("catalog server not reached: connection refused [E3010]"),
            "{err}"
        );
        let paused = Route::Paused(ProxyAddress::parse("http://u:secret@10.0.0.1:3128")?);
        let (_, out, _) = check(&paused, Ok(vec![0; 64]));
        assert!(
            out.starts_with("route: direct, proxy http://u:***@10.0.0.1:3128 paused\n"),
            "{out}"
        );
        let closed = Route::Blocked("configuration unreadable".to_owned());
        let (_, out, _) = check(&closed, Err("network closed".to_owned()));
        assert_eq!(out, "route: closed, configuration unreadable\n");
        Ok(())
    }
}
