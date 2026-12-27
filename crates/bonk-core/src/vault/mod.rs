// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod bios;
mod boot;
mod family;
mod grub;
mod images;
mod iso;
mod menu;
mod plan;
#[cfg(test)]
mod tests;

pub use bios::*;
pub use boot::*;
pub use family::*;
pub use grub::GrubInfo;
pub use images::*;
pub use iso::*;
pub use menu::menu;
pub use plan::*;
pub const VAULT_LABEL: &str = "BonkVault";
pub const EFI_NAME: &str = "BonkEFI";
pub const EFI_LABEL: &str = "BONKEFI";
const EFI_MIN_BYTES: u64 = 64 << 20;
const EFI_MAX_BYTES: u64 = 1 << 30;
const VAULT_MIN_BYTES: u64 = 64 << 20;
pub const MENU_PATH: &str = "bonk/grub.cfg";
pub const FAMILIES_PATH: &str = "bonk/families.json";
pub const CASPER_SCRIPT: &str = include_str!("initrd/casper.sh");
pub const VAULT_ISO_RULE: &str = include_str!("initrd/vault-iso.rules");
pub const INITRD_SCRIPTS: [(&str, &str); 2] = [
    ("bonk/casper/20iso_scan", CASPER_SCRIPT),
    ("bonk/udev/99-bonk-vault-iso.rules", VAULT_ISO_RULE),
];
