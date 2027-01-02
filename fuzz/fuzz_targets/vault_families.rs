// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![no_main]

use std::io::Cursor;
use std::sync::LazyLock;

use bonk_core::iso9660::{Iso, testing::image};
use bonk_core::vault::{families_in, family_errors, iso_kind, menu};
use libfuzzer_sys::fuzz_target;

static LIVE: LazyLock<Vec<u8>> =
    LazyLock::new(|| image("LIVE", &[("live/vmlinuz", 1), ("live/initrd.img", 1)]));

fuzz_target!(|data: &[u8]| {
    let families = families_in(data);
    assert!(!families.is_empty());
    assert!(
        families
            .iter()
            .all(|family| family_errors(family).is_empty())
    );
    assert!(menu(&families).contains("function detect"));
    if let Ok(mut iso) = Iso::open(Cursor::new(LIVE.as_slice())) {
        let _ = iso_kind(&mut iso, &families);
    }
});
