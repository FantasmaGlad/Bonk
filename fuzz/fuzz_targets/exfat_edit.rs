// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![no_main]

use std::sync::LazyLock;

use bonk_core::MemoryDevice;
use bonk_core::block::BlockDevice;
use bonk_core::format::exfat::edit::{Span, add_file, remove_file, verify_file};
use bonk_core::format::exfat::read::Reader;
use bonk_core::format::exfat::testing::edit_root;
use bonk_core::format::exfat::{self, Volume};
use libfuzzer_sys::fuzz_target;

const SECTORS: u64 = 3 << 11;
const SPAN: Span = Span {
    first_lba: 0,
    sectors: SECTORS,
};
const FAT: usize = 1 << 20;
const PRESENT: &str = "debian.iso";

static VOLUME: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let volume = Volume {
        first_lba: 0,
        sectors: SECTORS,
        label: Some("BonkVault"),
        volume_id: 7,
    };
    let mut dev = MemoryDevice::new(SECTORS * 512, 512).expect("device");
    exfat::write(&mut dev, &volume).expect("volume");
    let content = [7; 10_000];
    add_file(
        &mut dev,
        SPAN,
        PRESENT,
        10_000,
        false,
        &mut &content[..],
        &mut |_| true,
    )
    .expect("file");
    dev.as_bytes().to_vec()
});

fuzz_target!(|data: &[u8]| {
    let mut bytes = VOLUME.clone();
    let changes = data.as_chunks::<4>().0;
    for [area, low, high, value] in changes {
        let at = usize::from(u16::from_le_bytes([*low, *high]));
        match area % 3 {
            0 => bytes[at % 512] = *value,
            1 => bytes[FAT + at % 4096] = *value,
            _ => {}
        }
    }
    let Ok(mut dev) = MemoryDevice::from_bytes(bytes, 512) else {
        return;
    };
    let _ = edit_root(&mut dev, SPAN.first_lba, SPAN.sectors, |root| {
        for [area, low, high, value] in changes {
            if area % 3 == 2 {
                let at = usize::from(u16::from_le_bytes([*low, *high])) % 512;
                root[at] = *value;
            }
        }
    });
    if let Ok(reader) = Reader::open(&dev, SPAN.first_lba, SPAN.sectors) {
        let _ = reader.label();
        let _ = reader.files();
    }
    let _ = verify_file(&dev, SPAN, PRESENT, "", &mut |_| true);
    let _ = remove_file(&mut dev, SPAN, PRESENT);
    let _ = add_file(
        &mut dev,
        SPAN,
        "new.iso",
        5000,
        false,
        &mut &[1; 5000][..],
        &mut |_| true,
    );
    let _ = dev.flush();
});
