// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::Arc;

use bonk_ops::job::{BurnJob, DiscBackupJob, DiscReference, DiscVerifyJob};

use crate::errors::Code;
use crate::serve::Config;
use crate::serve::params::TransferParams;
use crate::serve::protocol::{Failure, failure};
use crate::transfer::{DiscSource, disc_reference};

use super::*;

pub(in crate::serve) fn prepare_disc(
    kind: DiscKind,
    p: &TransferParams,
    cfg: &Config,
) -> Result<Task, Failure> {
    let optical = Arc::clone(&cfg.optical);
    Ok(match kind {
        DiscKind::Burn => Task::Burn(
            BurnJob {
                drive: p.drive()?,
                source: p.source()?,
                elevation: p.elevation()?,
                expected_sha256: p.sha256.clone(),
                verify: !p.no_verify,
                erase: p.erase,
                test: p.test,
                speed: p.speed,
                copies: p.copies.unwrap_or(1),
                dry_run: p.dry_run,
                yes: p.yes,
            },
            optical,
        ),
        DiscKind::Verify => Task::DiscVerify(
            DiscVerifyJob {
                drive: p.drive()?,
                reference: reference(p, cfg)?,
            },
            optical,
        ),
        DiscKind::Backup => Task::DiscBackup(
            DiscBackupJob {
                drive: p.drive()?,
                destination: p.destination()?,
            },
            optical,
        ),
    })
}

fn reference(p: &TransferParams, cfg: &Config) -> Result<DiscReference, Failure> {
    match (&p.source, &p.image) {
        (Some(_), Some(_)) => {
            return Err(failure(
                Code::InvalidArgument,
                "source and image exclude each other: give one",
            ));
        }
        (None, None) => {
            return Err(failure(
                Code::ProtocolError,
                "parameter 'source' or 'image' required",
            ));
        }
        (Some(_), None) if p.catalog_url.is_some() || p.cache_dir.is_some() => {
            return Err(failure(
                Code::InvalidArgument,
                "catalog_url and cache_dir take an image of the signed catalog",
            ));
        }
        _ => {}
    }
    let given = DiscSource {
        source: p.source.as_deref(),
        entry: p.entry.as_deref(),
        image: p.image.as_deref(),
        catalog_url: p.catalog_url.as_deref(),
        cache_dir: p.cache_dir.as_deref(),
    };
    disc_reference(&given, &cfg.catalog).map_err(|e| failure(e.code, e.message))
}
