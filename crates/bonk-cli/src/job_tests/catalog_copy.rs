// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_catalog::Caches;

use super::vault::{BASE, served_catalog};
use super::*;
use crate::catalog::{Access, FetchFn, Query, report_value};

fn report(fetch: Option<FetchFn>, cache: &TempSource) -> Result<serde_json::Value, String> {
    let served = served_catalog(None).access();
    let access = Access {
        fetch: fetch.unwrap_or(served.fetch),
        ..served
    };
    report_value(&access, Some(BASE), Some(&cache.0), &Query::default())
        .map_err(|error| error.message)
}

#[test]
fn the_report_says_why_the_copy_is_shown() -> Result<(), String> {
    let cache = TempSource::path("catalog-copy");
    let received = report(None, &cache)?;
    assert_eq!(received["saved_copy"], false);
    assert!(received.get("saved_reason").is_none());
    let cut = report(
        Some(Box::new(|_, _, _| Err("no answer".to_owned()))),
        &cache,
    )?;
    assert_eq!(
        (&cut["saved_copy"], &cut["saved_reason"]),
        (&true.into(), &"not_received".into())
    );
    let forged = report(Some(Box::new(|_, _, _| Ok(vec![0; 64]))), &cache)?;
    assert_eq!(
        (&forged["saved_copy"], &forged["saved_reason"]),
        (&true.into(), &"refused".into())
    );
    Ok(())
}

#[test]
fn the_command_line_reads_a_refused_catalog_once_more_around_the_caches() -> Result<(), String> {
    let cache = TempSource::path("catalog-reread");
    let good = served_catalog(None).access().fetch;
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&asked);
    let read = report(
        Some(Box::new(move |address, limit, caches| {
            seen.borrow_mut().push(caches);
            match caches {
                Caches::Allowed => Ok(vec![0; 64]),
                Caches::Bypassed => good(address, limit, caches),
            }
        })),
        &cache,
    )?;
    assert_eq!(read["saved_copy"], false);
    assert_eq!(
        *asked.borrow(),
        [
            Caches::Allowed,
            Caches::Allowed,
            Caches::Bypassed,
            Caches::Bypassed
        ]
    );
    Ok(())
}
