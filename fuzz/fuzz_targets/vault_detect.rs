// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![no_main]

use std::sync::LazyLock;

use bonk_core::MemoryDevice;
use bonk_core::block::{BlockDevice, BlockError, check_access};
use bonk_core::fat::Kind;
use bonk_core::fat::testing::small;
use bonk_core::format::exfat::{self, Volume};
use bonk_core::partition::testing::{ESP, LINUX, gpt_image, reseal};
use bonk_core::vault::{self, VAULT_LABEL};
use libfuzzer_sys::fuzz_target;

const VAULT: u64 = 2048;
const VAULT_SECTORS: u64 = 3 << 11;
const EFI: u64 = VAULT + VAULT_SECTORS;
const EFI_SECTORS: u64 = 2880;
const HEAD: usize = 34 * 512;
const AREAS: [(u64, usize); 5] = [
    (0, HEAD),
    (VAULT * 512, 512),
    (VAULT * 512 + (1 << 20), 4096),
    (VAULT * 512 + (2 << 20), 1 << 15),
    (EFI * 512, 1 << 14),
];

static DISK: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let parts = [
        (VAULT, EFI - 1, LINUX, "BonkVault"),
        (EFI, EFI + EFI_SECTORS - 1, ESP, "BonkEFI"),
    ];
    let mut disk = gpt_image(EFI + EFI_SECTORS + 64, &parts);
    let fat = small(Kind::Fat12, &[("BONK/FAMILIES.JSO", b"[]")]).image;
    disk[EFI as usize * 512..][..fat.len()].copy_from_slice(&fat);
    let mut dev = MemoryDevice::from_bytes(disk, 512).expect("device");
    let volume = Volume {
        first_lba: VAULT,
        sectors: VAULT_SECTORS,
        label: Some(VAULT_LABEL),
        volume_id: 7,
    };
    exfat::write(&mut dev, &volume).expect("volume");
    assert!(vault::detect(&dev).is_ok_and(|plan| plan.is_some()));
    dev.as_bytes().to_vec()
});

struct Changed {
    head: Vec<u8>,
    bytes: Vec<(usize, u8)>,
}

impl BlockDevice for Changed {
    fn size(&self) -> u64 {
        DISK.len() as u64
    }

    fn block_size(&self) -> u32 {
        512
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        check_access(self.size(), 512, offset, buf.len())?;
        let start = offset as usize;
        buf.copy_from_slice(&DISK[start..start + buf.len()]);
        for (at, value) in self.head.iter().enumerate().skip(start).take(buf.len()) {
            buf[at - start] = *value;
        }
        for (at, value) in &self.bytes {
            if let Some(slot) = at.checked_sub(start).and_then(|at| buf.get_mut(at)) {
                *slot = *value;
            }
        }
        Ok(())
    }

    fn write_at(&mut self, _: u64, _: &[u8]) -> Result<(), BlockError> {
        unreachable!("a vault is detected without a write")
    }

    fn flush(&mut self) -> Result<(), BlockError> {
        Ok(())
    }
}

fuzz_target!(|data: &[u8]| {
    let mut head = DISK[..HEAD].to_vec();
    let mut bytes = Vec::new();
    for [area, low, high, value] in data.as_chunks::<4>().0 {
        let (start, len) = AREAS[usize::from(*area) % AREAS.len()];
        let at = start as usize + usize::from(u16::from_le_bytes([*low, *high])) % len;
        match head.get_mut(at) {
            Some(slot) => *slot = *value,
            None => bytes.push((at, *value)),
        }
    }
    reseal(&mut head, 1);
    let dev = Changed { head, bytes };
    if let Ok(Some(plan)) = vault::detect(&dev) {
        let _ = vault::images(&dev, &plan);
        let _ = vault::vault_families(&dev, &plan);
    }
});
