// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![no_main]

use bonk_core::MemoryDevice;
use bonk_core::partition::inspect;
use bonk_core::partition::testing::reseal;
use bonk_core::repair::repair_gpt;
use libfuzzer_sys::fuzz_target;

const SECTOR: usize = 512;
const PRIMARY_HEADER: usize = 1;

fn sectors(first: u64, last: u64, disk: &[u8]) -> Option<&[u8]> {
    let first = usize::try_from(first).ok()?.max(PRIMARY_HEADER + 1);
    let end = usize::try_from(last).ok()?.checked_add(1)?;
    disk.get(first.checked_mul(SECTOR)?..end.checked_mul(SECTOR)?)
}

fuzz_target!(|data: &[u8]| {
    let Some((&mode, rest)) = data.split_first() else {
        return;
    };
    let mut disk = rest[..rest.len() - rest.len() % SECTOR].to_vec();
    let last = (disk.len() / SECTOR).saturating_sub(1) as u64;
    for (bit, header) in [(1, 1), (2, last)] {
        if mode & bit != 0 {
            reseal(&mut disk, header);
        }
    }
    let Ok(mut dev) = MemoryDevice::from_bytes(disk.clone(), SECTOR as u32) else {
        return;
    };
    if repair_gpt(&mut dev).is_err() {
        return;
    }
    let Ok(Some(gpt)) = inspect(&dev).map(|layout| layout.gpt) else {
        return;
    };
    for entry in gpt.entries {
        let content = |disk| sectors(entry.first_lba, entry.last_lba, disk);
        assert_eq!(content(dev.as_bytes()), content(&disk));
    }
});
