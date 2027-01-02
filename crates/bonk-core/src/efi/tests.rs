// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used)]

use super::*;
use crate::analysis::HEAD_LEN;
use crate::fat::Kind;
use crate::fat::testing::small;
use crate::hybrid::testing::{dvd_iso, dvd_iso_with_fat};
use crate::partition::testing::{ESP, crowded_gpt, gpt_image};
use crate::pe::testing::{ARM64, X86_64, name, pe};

const ESP_START: u64 = 2048;

fn head(image: &[u8]) -> &[u8] {
    &image[..image.len().min(HEAD_LEN)]
}

fn disk(fat: &[u8]) -> Vec<u8> {
    let sectors = ESP_START + fat.len() as u64 / 512 + 64;
    let end = ESP_START + fat.len() as u64 / 512 - 1;
    let mut image = gpt_image(sectors, &[(ESP_START, end, ESP, "EFI")]);
    let at = ESP_START as usize * 512;
    image[at..at + fat.len()].copy_from_slice(fat);
    image
}

#[test]
fn gpt_disk_gives_the_loader_of_its_efi_partition() {
    let loader = pe(X86_64, &[]);
    let image = disk(&small(Kind::Fat12, &[("EFI/BOOT/BOOTX64.EFI", &loader)]).image);
    assert_eq!(
        loaders(image.as_slice(), head(&image)),
        [Loader {
            machine: Machine::X86_64,
            signer: Signer::Unsigned
        }]
    );
}

#[test]
fn iso_gives_each_loader_of_its_el_torito_image() {
    let shim = pe(X86_64, &name("Shim Signer"));
    let arm = pe(ARM64, &[]);
    let fat = small(
        Kind::Fat12,
        &[
            ("EFI/BOOT/BOOTX64.EFI", &shim),
            ("EFI/BOOT/BOOTAA64.EFI", &arm),
        ],
    );
    let image = dvd_iso_with_fat(&fat.image);
    assert_eq!(
        loaders(image.as_slice(), head(&image)),
        [
            Loader {
                machine: Machine::X86_64,
                signer: Signer::Other("Shim Signer".to_owned())
            },
            Loader {
                machine: Machine::Arm64,
                signer: Signer::Unsigned
            },
        ]
    );
}

#[test]
fn loader_for_another_processor_than_its_name_is_ignored() {
    let wrong = pe(X86_64, &[]);
    let image = disk(&small(Kind::Fat16, &[("EFI/BOOT/BOOTAA64.EFI", &wrong)]).image);
    assert_eq!(loaders(image.as_slice(), head(&image)), []);
}

struct SameVolume {
    silent_before: u64,
    head: Vec<u8>,
    volume: Vec<u8>,
    opened: std::cell::Cell<usize>,
}

impl ReadAt for SameVolume {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        if offset < self.head.len() as u64 {
            return self.head.as_slice().read_exact_at(offset, buf);
        }
        let within = offset % self.volume.len() as u64;
        self.opened
            .set(self.opened.get() + usize::from(within == 0 && buf.len() == 512));
        if offset < self.silent_before {
            buf.fill(0);
            return Ok(());
        }
        self.volume.as_slice().read_exact_at(within, buf)
    }
}

fn crowd(machine: u16, first_with_loader: u64) -> SameVolume {
    let volume = small(Kind::Fat12, &[("EFI/BOOT/BOOTX64.EFI", &pe(machine, &[]))]).image;
    let sectors = volume.len() as u64 / 512;
    let head = crowded_gpt(1000, ESP, |index| {
        ((index + 1) * sectors, (index + 2) * sectors - 1)
    });
    SameVolume {
        silent_before: (first_with_loader + 1) * volume.len() as u64,
        head,
        volume,
        opened: std::cell::Cell::new(0),
    }
}

#[test]
fn volumes_read_for_their_loaders_are_bounded() {
    let source = crowd(ARM64, 0);
    assert_eq!(loaders(&source, &source.head), []);
    assert_eq!(source.opened.get(), 32);
}

#[test]
fn loader_of_the_last_volume_read_is_found() {
    for (volume, found) in [(31, 1), (32, 0)] {
        let source = crowd(X86_64, volume);
        assert_eq!(loaders(&source, &source.head).len(), found, "{volume}");
    }
}

#[test]
fn loader_is_read_up_to_the_last_byte_allowed() {
    let loader = pe(X86_64, &[]);
    let volume = small(
        Kind::Fat12,
        &[
            ("EFI/BOOT/BOOTX64.EFI", &loader),
            ("EFI/BOOT/BOOTAA64.EFI", &pe(ARM64, &[])),
        ],
    )
    .image;
    let whole = loader.len() as u64;
    for (left, found) in [
        (whole - 1, 0),
        (whole, 1),
        (2 * whole - 1, 1),
        (2 * whole, 2),
    ] {
        let read = volume_loaders(volume.as_slice(), 0, &mut Budget::new(left));
        assert_eq!(read.len(), found, "{left} of {whole}");
    }
}

#[test]
fn without_a_readable_efi_volume_no_loader() {
    let unreadable = disk(&[0u8; 512 * 64]);
    let plain = vec![0u8; 1 << 20];
    for image in [unreadable, plain, dvd_iso(4)] {
        assert_eq!(loaders(image.as_slice(), head(&image)), []);
    }
}

#[test]
fn every_processor_has_one_removable_loader() {
    assert_eq!(removable_file("x86_64"), Some("BOOTX64.EFI"));
    assert_eq!(removable_file("aarch64"), Some("BOOTAA64.EFI"));
    assert_eq!(removable_file("i686"), Some("BOOTIA32.EFI"));
    assert_eq!(removable_file("riscv64"), Some("BOOTRISCV64.EFI"));
    assert_eq!(removable_file("mips"), None);
    for (index, loader) in LOADERS.iter().enumerate() {
        assert!(
            LOADERS[..index]
                .iter()
                .all(|other| other.arch != loader.arch
                    && other.file != loader.file
                    && other.machine != loader.machine),
            "{}",
            loader.arch
        );
    }
}
