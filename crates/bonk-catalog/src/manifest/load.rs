// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use super::copy::{self, Pair};
use super::verify::verify;
use super::*;
use crate::Caches;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub catalog: Catalog,
    pub saved: Option<SavedReason>,
}

pub const MANIFEST: &str = "catalog.json";
pub const SIGNATURE: &str = "catalog.json.sig";

pub type Fetch<'a> = dyn Fn(&str, u64, Caches) -> Result<Vec<u8>, String> + 'a;

enum Failure {
    NotReceived(String),
    Refused(CatalogError),
}

impl Failure {
    fn may_come_from_a_cache(&self) -> bool {
        matches!(
            self,
            Self::Refused(
                CatalogError::BadSignature
                    | CatalogError::Rollback { .. }
                    | CatalogError::Expired { .. }
            )
        )
    }
}

pub fn load(
    base: &str,
    dir: &Path,
    now_unix: u64,
    keys: &[[u8; 32]],
    fetch: &Fetch<'_>,
) -> Result<Loaded, CatalogError> {
    let trust = trust(dir, now_unix, keys);
    let received = receive(base, &trust, fetch, Caches::Allowed).or_else(|first| {
        if !first.may_come_from_a_cache() {
            return Err(first);
        }
        receive(base, &trust, fetch, Caches::Bypassed).map_err(|second| match second {
            Failure::NotReceived(_) => first,
            Failure::Refused(_) => second,
        })
    });
    match received {
        Ok((catalog, pair)) => {
            keep(dir, keys, &catalog, &pair);
            Ok(Loaded {
                catalog,
                saved: None,
            })
        }
        Err(failure) => fall_back(base, dir, &trust, failure),
    }
}

fn trust<'a>(dir: &Path, now_unix: u64, keys: &'a [[u8; 32]]) -> Trust<'a> {
    Trust {
        keys,
        now_unix,
        seen_sequence: copy::sequence(dir, keys),
    }
}

fn receive(
    base: &str,
    trust: &Trust<'_>,
    fetch: &Fetch<'_>,
    caches: Caches,
) -> Result<(Catalog, Pair), Failure> {
    let read = |name: &str| {
        fetch(&format!("{base}{name}"), MANIFEST_LIMIT, caches).map_err(|detail| {
            log::warn!(target: "bonk::catalog", file = name, error = detail.as_str(), caches:? = caches; "catalog file not received");
            Failure::NotReceived(detail)
        })
    };
    let pair = Pair {
        manifest: read(MANIFEST)?,
        signature: read(SIGNATURE)?,
    };
    match verify(&pair.manifest, &pair.signature, trust) {
        Ok(catalog) => Ok((catalog, pair)),
        Err(error) => {
            log::warn!(target: "bonk::catalog", error:% = error, base = base, caches:? = caches; "catalog received and refused");
            Err(Failure::Refused(error))
        }
    }
}

fn keep(dir: &Path, keys: &[[u8; 32]], catalog: &Catalog, pair: &Pair) {
    match copy::keep(dir, keys, catalog.sequence, pair) {
        Ok(true) => {}
        Ok(false) => {
            log::info!(target: "bonk::catalog", sequence = catalog.sequence; "a newer catalog copy was saved meanwhile");
        }
        Err(error) => {
            log::warn!(target: "bonk::catalog", error:% = error; "catalog copy not saved");
        }
    }
}

fn fall_back(
    base: &str,
    dir: &Path,
    trust: &Trust<'_>,
    failure: Failure,
) -> Result<Loaded, CatalogError> {
    let (saved, refusal) = match failure {
        Failure::Refused(_) if !failure.may_come_from_a_cache() => return Err(failure.into()),
        Failure::NotReceived(_) => (SavedReason::NotReceived, None),
        Failure::Refused(ref error) => (SavedReason::Refused, Some(error)),
    };
    match (copy::open(dir, trust), refusal) {
        (Ok(catalog), refusal) => {
            if let Some(error) = refusal {
                log::error!(target: "bonk::catalog", error:% = error, base = base, sequence = catalog.sequence; "the catalog received is refused and not used: the saved copy is");
            }
            Ok(Loaded {
                catalog,
                saved: Some(saved),
            })
        }
        (Err(CatalogError::Unavailable(_)), _) | (Err(_), Some(_)) => Err(failure.into()),
        (Err(copy_refused), None) => Err(copy_refused),
    }
}

impl From<Failure> for CatalogError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::NotReceived(detail) => Self::Unavailable(detail),
            Failure::Refused(error) => error,
        }
    }
}

pub fn saved(dir: &Path, now_unix: u64, keys: &[[u8; 32]]) -> Result<Catalog, CatalogError> {
    copy::open(dir, &trust(dir, now_unix, keys))
}
