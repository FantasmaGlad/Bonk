// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![no_main]
use std::io::Cursor;
use std::sync::LazyLock;

use bonk_core::iso9660::Iso;
use bonk_core::vault::{VaultFamily, default_families, iso_kind};
use libfuzzer_sys::fuzz_target;

static FAMILIES: LazyLock<Vec<VaultFamily>> = LazyLock::new(default_families);

fuzz_target!(|data: &[u8]| {
    if let Ok(mut iso) = Iso::open(Cursor::new(data)) {
        let _ = iso_kind(&mut iso, &FAMILIES);
    }
});
