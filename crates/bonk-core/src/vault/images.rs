// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use sha2::{Digest, Sha256};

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
    if location && let Err(refused) = record_place(dev, span, &added) {
        if let Err(kept) = remove_image(dev, plan, name) {
            log::warn!(target: "bonk::vault", name = name, error = kept.to_string().as_str(); "image without its recorded place not taken off");
        }
        return Err(refused);
    }
    Ok(added)
}

fn record_place(
    dev: &mut dyn BlockDevice,
    span: exfat::edit::Span,
    added: &exfat::edit::Added,
) -> Result<(), FormatError> {
    let place = location_file(added.volume_offset);
    let name = location_name(&added.name);
    remove_place(dev, span, &name)?;
    exfat::edit::add_file(
        dev,
        span,
        &name,
        place.len() as u64,
        true,
        &mut place.as_slice(),
        &mut |_| true,
    )
    .map(drop)
}

pub const LOCATION_SUFFIX: &str = ".bonk";

fn location_name(name: &str) -> String {
    format!("{name}{LOCATION_SUFFIX}")
}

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
    added: &exfat::edit::Added,
    location: bool,
    advance: &mut dyn FnMut(u64) -> bool,
) -> Result<(), FormatError> {
    let span = vault_span(plan);
    exfat::edit::verify_file(dev, span, &added.name, &added.sha256, advance)?;
    if !location {
        return Ok(());
    }
    let place = crate::write::hex(&Sha256::digest(location_file(added.volume_offset)));
    exfat::edit::verify_file(dev, span, &location_name(&added.name), &place, &mut |_| {
        true
    })
}

pub fn remove_image(
    dev: &mut dyn BlockDevice,
    plan: &VaultPlan,
    name: &str,
) -> Result<u64, FormatError> {
    let span = vault_span(plan);
    let freed = exfat::edit::remove_file(dev, span, name)?;
    remove_place(dev, span, &location_name(name))?;
    Ok(freed)
}

fn remove_place(
    dev: &mut dyn BlockDevice,
    span: exfat::edit::Span,
    name: &str,
) -> Result<(), FormatError> {
    match exfat::edit::remove_file(dev, span, name) {
        Ok(_) | Err(FormatError::Name(_)) => Ok(()),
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
