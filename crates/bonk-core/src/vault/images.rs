// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::block::BlockDevice;
use crate::format::FormatError;
use crate::format::exfat;
use crate::format::exfat::read::{FileEntry, Reader};

use super::*;

pub fn add_image(
    dev: &mut dyn BlockDevice,
    plan: &VaultPlan,
    name: &str,
    size: u64,
    location: bool,
    reader: &mut dyn std::io::Read,
    advance: &mut dyn FnMut(u64) -> bool,
) -> Result<exfat::edit::Added, FormatError> {
    let span = vault_span(plan);
    let added = exfat::edit::add_file(dev, span, name, size, false, reader, advance)?;
    if location {
        let location = location_file(added.volume_offset);
        let size = location.len() as u64;
        exfat::edit::add_file(
            dev,
            span,
            &format!("{name}{LOCATION_SUFFIX}"),
            size,
            true,
            &mut location.as_slice(),
            &mut |_| true,
        )?;
    }
    Ok(added)
}

pub const LOCATION_SUFFIX: &str = ".bonk";

pub(super) fn vault_span(plan: &VaultPlan) -> exfat::edit::Span {
    exfat::edit::Span {
        first_lba: plan.vault.first_lba,
        sectors: plan.vault.sectors(),
    }
}

pub(super) fn location_file(volume_offset: u64) -> Vec<u8> {
    format!("set bonk_offset={volume_offset}\n").into_bytes()
}

pub fn verify_image(
    dev: &dyn BlockDevice,
    plan: &VaultPlan,
    name: &str,
    sha256: &str,
    advance: &mut dyn FnMut(u64) -> bool,
) -> Result<(), FormatError> {
    exfat::edit::verify_file(dev, vault_span(plan), name, sha256, advance)
}

pub fn remove_image(
    dev: &mut dyn BlockDevice,
    plan: &VaultPlan,
    name: &str,
) -> Result<u64, FormatError> {
    let span = vault_span(plan);
    let freed = exfat::edit::remove_file(dev, span, name)?;
    match exfat::edit::remove_file(dev, span, &format!("{name}{LOCATION_SUFFIX}")) {
        Ok(_) | Err(FormatError::Name(_)) => Ok(freed),
        Err(other) => Err(other),
    }
}

pub fn images(dev: &dyn BlockDevice, plan: &VaultPlan) -> Result<Vec<FileEntry>, FormatError> {
    let files = Reader::open(dev, plan.vault.first_lba, plan.vault.sectors())?.files()?;
    Ok(files
        .into_iter()
        .filter(|file| {
            file.path
                .rsplit('/')
                .next()
                .is_some_and(|name| name.to_ascii_lowercase().ends_with(".iso"))
        })
        .collect())
}
