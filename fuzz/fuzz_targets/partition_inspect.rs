// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![no_main]

use bonk_core::MemoryDevice;
use bonk_core::partition::inspect;
use bonk_core::partition::testing::reseal;
use libfuzzer_sys::fuzz_target;

const SECTOR: usize = 512;

fuzz_target!(|data: &[u8]| {
    let Some((&mode, rest)) = data.split_first() else {
        return;
    };
    let mut disk = rest[..rest.len() - rest.len() % SECTOR].to_vec();
    if mode & 1 == 1 {
        reseal(&mut disk, 1);
    }
    if let Ok(dev) = MemoryDevice::from_bytes(disk, SECTOR as u32)
        && let Ok(layout) = inspect(&dev)
    {
        let entries = layout.gpt.map_or(0, |gpt| gpt.entries.len());
        assert!(layout.findings.len() <= 32 + 4 * entries);
    }
});
