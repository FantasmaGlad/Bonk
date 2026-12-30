// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::format::table::TableKind;
use bonk_hal::Elevation;

use bonk_ops::job::{
    Target, TraceIo, VaultAddJob, VaultInitJob, VaultListJob, VaultRemoveJob, VaultUpdateJob,
    vault_writes,
};

use crate::serve::Config;
use crate::serve::params::TransferParams;
use crate::serve::protocol::{Failure, failure};

use super::*;

pub(in crate::serve) fn vault_grub(
    p: &TransferParams,
    cfg: &Config,
) -> Result<(bonk_core::vault::VaultBoot, bonk_core::vault::GrubInfo), Failure> {
    let source = crate::vault::GrubSource {
        grub_dir: p.grub_dir.clone(),
        catalog_url: p.catalog_url.clone(),
        cache_dir: p.cache_dir.clone(),
        families: None,
    };
    crate::vault::grub(&source, &cfg.catalog).map_err(|e| failure(e.code, e.message))
}

pub(in crate::serve) fn prepare_vault(
    kind: VaultKind,
    p: &TransferParams,
    cfg: &Config,
) -> Result<Task, Failure> {
    let (target, trace_io, elevation) = (p.target()?, p.trace()?, p.elevation()?);
    Ok(match kind {
        VaultKind::List => Task::VaultList(VaultListJob {
            target,
            options: p.options(&cfg.view),
            trace_io,
            elevation,
        }),
        VaultKind::Init => vault_init_task(target, trace_io, elevation, p, cfg)?,
        VaultKind::Add => vault_add_task(target, trace_io, elevation, p, cfg)?,
        VaultKind::Remove => Task::VaultRemove(VaultRemoveJob {
            target,
            name: required(p.name.clone(), "name")?,
            options: p.write_options(),
            trace_io,
            yes: p.yes,
            force: p.force,
            elevation,
        }),
        VaultKind::Update => {
            let (boot, grub) = vault_grub(p, cfg)?;
            Task::VaultUpdate(Box::new(VaultUpdateJob {
                target,
                boot,
                grub: Some(grub),
                options: p.write_options(),
                trace_io,
                dry_run: p.dry_run,
                yes: p.yes,
                force: p.force,
                elevation,
            }))
        }
    })
}

fn vault_add_task(
    target: Target,
    trace_io: Option<TraceIo>,
    elevation: Elevation,
    p: &TransferParams,
    cfg: &Config,
) -> Result<Task, Failure> {
    Ok(Task::VaultAdd(VaultAddJob {
        target,
        source: required(p.iso.clone(), "iso")?,
        expected_sha256: None,
        name: None,
        options: p.write_options(),
        trace_io,
        yes: p.yes,
        force: p.force,
        elevation,
        families: crate::catalog::saved_families(&cfg.catalog, p.cache_dir.as_deref()),
    }))
}

pub(in crate::serve) fn vault_init_task(
    target: Target,
    trace_io: Option<TraceIo>,
    elevation: Elevation,
    p: &TransferParams,
    cfg: &Config,
) -> Result<Task, Failure> {
    let (boot, grub) = if vault_writes(p.dry_run, p.yes, p.force) {
        let (boot, grub) = vault_grub(p, cfg)?;
        (boot, Some(grub))
    } else {
        (bonk_core::vault::VaultBoot::default(), None)
    };
    Ok(Task::VaultInit(Box::new(VaultInitJob {
        target,
        boot,
        grub,
        table: p.table(TableKind::VAULT_DEFAULT)?,
        options: p.write_options(),
        trace_io,
        dry_run: p.dry_run,
        yes: p.yes,
        force: p.force,
        elevation,
    })))
}
