// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn with_grub(grub: &str) -> Vec<u8> {
    let mut bytes = manifest(1, NOW + 1, &debian());
    bytes.truncate(bytes.len() - 1);
    bytes.extend(format!(r#","grub":{grub}}}"#).into_bytes());
    bytes
}

fn grub(efi_path: &str) -> String {
    grub_with(efi_path, "grub/2.14/bios/core.img")
}

fn grub_with(efi_path: &str, core_path: &str) -> String {
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    format!(
        r#"{{"version":"2.14","released":"2026-01-14","build":"6e330c761ee82877","efi":{{"x86_64":{{"path":"{efi_path}","sha256":"{a}","size_bytes":1}}}},"bios":{{"boot":{{"path":"grub/2.14/bios/boot.img","sha256":"{a}","size_bytes":512}},"core":{{"path":"{core_path}","sha256":"{a}","size_bytes":4}}}},"source":{{"path":"grub/2.14/grub-2.14.tar.xz","sha256":"{b}","size_bytes":2}},"source_signature":{{"path":"grub/2.14/grub-2.14.tar.xz.sig","sha256":"{b}","size_bytes":3}}}}"#
    )
}

#[test]
fn grub_entry_reads_and_stays_in_the_catalog_folder() -> Result<(), Box<dyn std::error::Error>> {
    let (key, public) = pair(1)?;
    let catalog = check(&manifest(1, NOW + 1, &debian()), &key, &[public], 0)?;
    assert_eq!(catalog.grub, None);
    let catalog = check(
        &with_grub(&grub("grub/2.14/BOOTX64.EFI")),
        &key,
        &[public],
        0,
    )?;
    let entry = catalog.grub.ok_or("no grub entry")?;
    assert_eq!(entry.efi["x86_64"].path, "grub/2.14/BOOTX64.EFI");
    assert_eq!(
        entry.bios.map(|bios| bios.core.path).as_deref(),
        Some("grub/2.14/bios/core.img")
    );
    for path in [
        "../BOOTX64.EFI",
        "/BOOTX64.EFI",
        "https://other/BOOTX64.EFI",
    ] {
        for entry_json in [grub(path), grub_with("grub/2.14/BOOTX64.EFI", path)] {
            assert!(matches!(
                check(&with_grub(&entry_json), &key, &[public], 0),
                Err(CatalogError::InvalidGrub(_))
            ));
        }
    }
    Ok(())
}
