// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![no_main]

use bonk_core::MemoryDevice;
use bonk_core::fat::Fat;
use bonk_core::partition::testing::reseal;
use bonk_core::partition::{Layout, inspect};
use bonk_core::repair::repair_gpt;
use libfuzzer_sys::fuzz_target;

const SECTOR: usize = 512;
const PRIMARY_HEADER: u64 = 1;
const PROTECTIVE: u8 = 0xEE;
const WHOLE_DISK: [&[u8]; 3] = [b"EXFAT   ", b"NTFS    ", b"-FVE-FS-"];

fn sectors(first: u64, last: u64, disk: &[u8]) -> Option<&[u8]> {
    let first = usize::try_from(first).ok()?;
    let end = usize::try_from(last).ok()?.checked_add(1)?;
    disk.get(first.checked_mul(SECTOR)?..end.checked_mul(SECTOR)?)
}

fn assert_mbr_use_kept(before: &Layout, disk: &[u8], repaired: &[u8]) {
    let mbr = before.mbr.as_ref();
    for entry in mbr.iter().flat_map(|mbr| &mbr.entries) {
        if entry.kind == PROTECTIVE || entry.sectors == 0 {
            continue;
        }
        let first = u64::from(entry.start_lba);
        let last = first + u64::from(entry.sectors) - 1;
        let last = last.min((disk.len() / SECTOR) as u64 - 1);
        let first = first.max(PRIMARY_HEADER);
        assert!(sectors(first, last, disk) == sectors(first, last, repaired));
    }
    if !mbr.is_some_and(|mbr| mbr.signature_valid && mbr.protective) {
        assert!(disk[..SECTOR] == repaired[..SECTOR]);
        assert!(!WHOLE_DISK.contains(&&disk[3..11]), "volume overwritten");
        assert!(Fat::open(disk, 0).is_none(), "FAT volume overwritten");
    }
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
    let Ok(before) = inspect(&dev) else {
        return;
    };
    if repair_gpt(&mut dev).is_err() {
        assert!(dev.as_bytes() == disk, "changed by a refused repair");
        return;
    }
    assert_mbr_use_kept(&before, &disk, dev.as_bytes());
    let Ok(Some(gpt)) = inspect(&dev).map(|layout| layout.gpt) else {
        return;
    };
    for entry in gpt.entries {
        let first = entry.first_lba.max(PRIMARY_HEADER + 1);
        let content = |disk| sectors(first, entry.last_lba, disk);
        assert!(content(dev.as_bytes()) == content(&disk));
    }
});
