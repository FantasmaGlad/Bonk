// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::BlockDevice;
use bonk_core::vault::{self, VaultPlan};
use bonk_core::write::{Control, Phase, Progress};
use bonk_hal::Access;

use super::target::{OpenRequest, choose, open_target};
use super::types::{Deps, JobError, Target, TargetInfo, fail};
use super::write::{announce, confirm_internal};
use crate::errors::Code;

mod edit;
mod init;
mod list;
#[cfg(test)]
mod tests;
mod update;

pub use edit::*;
pub use init::*;
pub use list::*;
pub use update::*;

fn open_vault(
    target: &Target,
    request: &OpenRequest,
    force: bool,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(Box<dyn BlockDevice>, TargetInfo, VaultPlan), JobError> {
    let chosen = choose(target, request.options, request.access, deps)?;
    if request.access == Access::ReadWrite {
        confirm_internal(
            &chosen,
            request.options,
            force,
            "its vault would be changed",
        )?;
        if chosen.disk().is_some() {
            announce(Phase::Authorize, None, deps, progress)?;
        }
    }
    let (device, info, _) = open_target(chosen, request, deps)?;
    let plan = detected(&*device)?;
    Ok((device, info, plan))
}

fn detected(device: &dyn BlockDevice) -> Result<VaultPlan, JobError> {
    vault::detect(device).map_err(read_error)?.ok_or_else(|| {
        fail(
            Code::NotAVault,
            "no Bonk vault on this disk: prepare it with `bonk vault init`",
        )
    })
}
