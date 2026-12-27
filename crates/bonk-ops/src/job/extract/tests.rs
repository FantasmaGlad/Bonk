// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::BlockError;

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
