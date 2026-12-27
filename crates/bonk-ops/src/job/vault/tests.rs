// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use bonk_core::format::Ids;
use bonk_core::format::table::TableKind;
use bonk_core::vault::{self, VaultBoot};

use crate::errors::Code;

use bonk_core::MemoryDevice;

use super::*;

#[test]
fn cancel_stops_before_the_volumes() {
    let mut device = MemoryDevice::new(256 << 20, 512).unwrap();
    let result = write_vault(
        &mut device,
        TableKind::Mbr,
        &Ids::from_seed(b"test"),
        &VaultBoot::default(),
        &|| true,
    );
    assert_eq!(result.err().map(|e| e.code), Some(Code::Cancelled));
    assert_eq!(vault::detect(&device).unwrap(), None);
}

#[test]
fn disk_too_small_receives_nothing() {
    let mut device = MemoryDevice::new(100 << 20, 512).unwrap();
    let result = write_vault(
        &mut device,
        TableKind::Mbr,
        &Ids::from_seed(b"test"),
        &VaultBoot::default(),
        &|| false,
    );
    assert_eq!(result.err().map(|e| e.code), Some(Code::FormatFailed));
    assert!(device.as_bytes().iter().all(|b| *b == 0));
}

#[test]
fn spaces_in_an_iso_name_become_underscores() {
    use super::edit::vault_name;
    let path = std::path::Path::new("/tmp/Ubuntu 26.04 desktop.iso");
    assert_eq!(
        vault_name(path, None).ok().as_deref(),
        Some("Ubuntu_26.04_desktop.iso")
    );
    assert_eq!(
        vault_name(path, Some("my copy.ISO")).ok().as_deref(),
        Some("my_copy.ISO")
    );
    let refused = vault_name(path, Some("image.img")).err();
    assert_eq!(refused.map(|e| e.code), Some(Code::IsoNotForVault));
}

#[test]
fn an_iso_extension_the_menu_does_not_list_is_written_in_lower_case() {
    use super::edit::vault_name;
    let path = std::path::Path::new("/tmp/Debian 13.Iso");
    assert_eq!(
        vault_name(path, None).ok().as_deref(),
        Some("Debian_13.iso")
    );
    for kept in ["live.iso", "live.ISO"] {
        assert_eq!(vault_name(path, Some(kept)).ok().as_deref(), Some(kept));
    }
    assert_eq!(
        vault_name(path, Some("live.iSo")).ok().as_deref(),
        Some("live.iso")
    );
}
