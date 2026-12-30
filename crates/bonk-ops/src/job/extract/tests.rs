// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use bonk_core::{BlockDevice, BlockError};

use super::*;

#[test]
fn bios_is_announced_only_with_512_byte_sectors() {
    let image = WindowsImage {
        items: Vec::new(),
        directories: Vec::new(),
        signer: Signer::Unsigned,
        architectures: vec![Machine::X86_64],
        wim_parts: 0,
        bios_loader: true,
    };
    assert_eq!(
        image.describe(TableKind::Mbr, 512).firmware,
        [Firmware::Uefi, Firmware::Bios]
    );
    assert_eq!(
        image.describe(TableKind::Mbr, 4096).firmware,
        [Firmware::Uefi]
    );
    assert_eq!(
        image.describe(TableKind::Gpt, 512).firmware,
        [Firmware::Uefi]
    );
}

#[test]
fn mbr_past_2_tib_is_refused_with_the_format_code() {
    let error = partition_plan(4 << 40, 512, TableKind::Mbr).err();
    assert_eq!(error.map(|e| e.code), Some(Code::FormatFailed));
    assert!(partition_plan(4 << 40, 512, TableKind::Gpt).is_ok());
}

#[test]
fn media_gone_during_the_copy_is_reported() {
    let full = io::Error::from(io::ErrorKind::StorageFull);
    let error = format_failure(Code::WriteFailed, FormatError::Device(BlockError::Io(full)));
    assert_eq!(error.code, Code::WriteFailed);
    assert!(error.message.contains("unplugged"), "{}", error.message);
}

#[test]
fn a_partition_table_read_back_wrong_fails_the_verification() {
    let image = WindowsImage {
        items: Vec::new(),
        directories: Vec::new(),
        signer: Signer::Unsigned,
        architectures: vec![Machine::X86_64],
        wim_parts: 0,
        bios_loader: true,
    };
    let ids = bonk_core::format::Ids::from_seed(b"test");
    for (table, damaged) in [(TableKind::Mbr, 454), (TableKind::Gpt, 1024 + 40)] {
        let mut device = bonk_core::MemoryDevice::new(128 << 20, 512).unwrap();
        let (layout, volume, _) = write_volume(&mut device, &image, table, &ids).unwrap();
        layout.finish(&mut device, &volume).unwrap();
        let verified = |device: &mut bonk_core::MemoryDevice| {
            let table = WrittenTable {
                kind: table,
                ids: &ids,
            };
            verify_all(device, &table, &layout, &volume, &[], 0, &mut |_| {
                Control::Continue
            })
        };
        assert!(verified(&mut device).is_ok());
        let sector = damaged / 512 * 512;
        let mut bytes = [0u8; 512];
        device.read_at(sector, &mut bytes).unwrap();
        bytes[(damaged - sector) as usize] ^= 1;
        device.write_at(sector, &bytes).unwrap();
        let error = verified(&mut device).err().unwrap();
        assert_eq!(error.code, Code::VerifyMismatch);
        assert!(
            error.message.contains("partition table"),
            "{}",
            error.message
        );
    }
}
