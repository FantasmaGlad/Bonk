// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::format::{FormatError, Ids};
use bonk_core::vault::{self, GrubInfo, VaultBoot};
use bonk_core::write::{Control, Phase, Progress};
use bonk_hal::{Access, Elevation, FilterOptions};
use schemars::JsonSchema;
use serde::Serialize;

use crate::errors::Code;
use crate::job::target::fresh_seed;
use crate::job::types::{Deps, JobError, SCHEMA_VERSION, Target, TargetInfo, TraceIo, fail};
use crate::job::verify::drop_cache_before_verify;

use super::*;

pub struct VaultUpdateJob {
    pub target: Target,
    pub boot: VaultBoot,
    pub grub: Option<GrubInfo>,
    pub options: FilterOptions,
    pub trace_io: Option<TraceIo>,
    pub dry_run: bool,
    pub yes: bool,
    pub force: bool,
    pub elevation: Elevation,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct VaultUpdateDone {
    pub schema_version: u32,
    /// `plan` or `result`.
    pub event: &'static str,
    pub dry_run: bool,
    pub target: TargetInfo,
    pub grub: Option<GrubInfo>,
    /// GRUB for BIOS machines in the MBR and the sectors before the first partition.
    pub bios: bool,
    /// The boot partition already held these exact files, and the MBR this GRUB for BIOS.
    pub up_to_date: bool,
    /// Written now.
    pub updated: bool,
    /// Boot partition and MBR read back after writing.
    pub verified: bool,
}

pub fn vault_update(
    job: &VaultUpdateJob,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<VaultUpdateDone, JobError> {
    let dry_run = !vault_writes(job.dry_run, job.yes, job.force);
    let request = OpenRequest {
        access: if dry_run {
            Access::ReadOnly
        } else {
            Access::ReadWrite
        },
        ..OpenRequest::read_write(job.options, job.elevation, job.trace_io, None)
    };
    let (mut device, info, plan) = open_vault(&job.target, &request, job.force, deps, progress)?;
    let up_to_date = vault::boot_matches(&*device, &plan, &job.boot).map_err(read_error)?;
    let block_size = device.block_size();
    let done = |event, updated, verified, target| VaultUpdateDone {
        schema_version: SCHEMA_VERSION,
        event,
        dry_run,
        target,
        grub: job.grub.clone(),
        bios: job.boot.bios_on(block_size).is_some(),
        up_to_date,
        updated,
        verified,
    };
    if up_to_date || dry_run {
        return Ok(done(
            if dry_run { "plan" } else { "result" },
            false,
            false,
            info,
        ));
    }
    if (deps.io.cancelled)() {
        return Err(fail(Code::Cancelled, "cancelled before updating the vault"));
    }
    let _ = progress(&Progress::begun(Phase::Write, None));
    log::info!(target: "bonk::write", target_path = info.path.as_str(); "vault update starting");
    write_and_read_back(&mut *device, &plan, &job.boot, &info.path)?;
    log::info!(target: "bonk::write", "vault update finished");
    Ok(done("result", true, true, info))
}

fn write_and_read_back(
    device: &mut dyn BlockDevice,
    plan: &VaultPlan,
    boot: &VaultBoot,
    path: &str,
) -> Result<(), JobError> {
    let ids = Ids::from_seed(&fresh_seed(path));
    vault::write_boot(device, plan, &ids, boot).map_err(init_error)?;
    device
        .flush()
        .map_err(|e| init_error(FormatError::Device(e)))?;
    drop_cache_before_verify(device);
    vault::verify_boot(device, plan, &ids, boot)
        .map_err(|e| read_back_error(e, "the boot partition"))
}
