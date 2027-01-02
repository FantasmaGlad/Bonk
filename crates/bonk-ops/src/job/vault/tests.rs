// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use bonk_core::format::Ids;
use bonk_core::format::table::TableKind;
use bonk_core::vault::{self, VaultBoot};

use crate::errors::Code;

use bonk_core::write::{Control, Phase, Progress};
use bonk_core::{BlockError, MemoryDevice};

use super::*;

#[test]
fn cancel_stops_before_the_volumes() {
    let mut device = MemoryDevice::new(256 << 20, 512).unwrap();
    let result = write_vault(
        &mut device,
        TableKind::Mbr,
        &Ids::from_seed(b"test"),
        &VaultBoot::default(),
        &|| true,
    );
    assert_eq!(result.err().map(|e| e.code), Some(Code::Cancelled));
    assert_eq!(vault::detect(&device).unwrap(), None);
}

#[test]
fn disk_too_small_receives_nothing() {
    let mut device = MemoryDevice::new(100 << 20, 512).unwrap();
    let result = write_vault(
        &mut device,
        TableKind::Mbr,
        &Ids::from_seed(b"test"),
        &VaultBoot::default(),
        &|| false,
    );
    assert_eq!(result.err().map(|e| e.code), Some(Code::FormatFailed));
    assert!(device.as_bytes().iter().all(|b| *b == 0));
}

#[test]
fn spaces_in_an_iso_name_become_underscores() {
    use super::edit::vault_name;
    let path = std::path::Path::new("/tmp/Ubuntu 26.04 desktop.iso");
    assert_eq!(
        vault_name(path, None).ok().as_deref(),
        Some("Ubuntu_26.04_desktop.iso")
    );
    assert_eq!(
        vault_name(path, Some("my copy.ISO")).ok().as_deref(),
        Some("my_copy.ISO")
    );
    let refused = vault_name(path, Some("image.img")).err();
    assert_eq!(refused.map(|e| e.code), Some(Code::IsoNotForVault));
}

#[test]
fn an_iso_extension_the_menu_does_not_list_is_written_in_lower_case() {
    use super::edit::vault_name;
    let path = std::path::Path::new("/tmp/Debian 13.Iso");
    assert_eq!(
        vault_name(path, None).ok().as_deref(),
        Some("Debian_13.iso")
    );
    for kept in ["live.iso", "live.ISO"] {
        assert_eq!(vault_name(path, Some(kept)).ok().as_deref(), Some(kept));
    }
    assert_eq!(
        vault_name(path, Some("live.iSo")).ok().as_deref(),
        Some("live.iso")
    );
}

struct Unflushed {
    inner: MemoryDevice,
    pending: bool,
}

impl BlockDevice for Unflushed {
    fn size(&self) -> u64 {
        self.inner.size()
    }
    fn block_size(&self) -> u32 {
        self.inner.block_size()
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        self.inner.read_at(offset, buf)
    }
    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
        self.pending = true;
        self.inner.write_at(offset, data)
    }
    fn flush(&mut self) -> Result<(), BlockError> {
        self.pending = false;
        Ok(())
    }
}

#[test]
fn a_cancelled_add_leaves_nothing_in_the_cache_of_the_drive() {
    let (inner, plan) = prepared();
    let mut device = Unflushed {
        inner,
        pending: false,
    };
    let error = adding(&mut device, &plan, Some(Phase::Write)).err();
    assert_eq!(error.map(|e| e.code), Some(Code::Cancelled));
    assert!(!device.pending, "written and not flushed");
}

struct Unplugged {
    inner: MemoryDevice,
    reading_back: bool,
    altered: bool,
}

impl BlockDevice for Unplugged {
    fn size(&self) -> u64 {
        self.inner.size()
    }
    fn block_size(&self) -> u32 {
        self.inner.block_size()
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        if self.reading_back && !self.altered {
            return Err(BlockError::Io(std::io::ErrorKind::NotConnected.into()));
        }
        self.inner.read_at(offset, buf)?;
        if self.reading_back && buf.len() > 1 << 20 {
            buf[0] ^= 1;
        }
        Ok(())
    }
    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
        self.inner.write_at(offset, data)
    }
    fn flush(&mut self) -> Result<(), BlockError> {
        Ok(())
    }
    fn drop_cache(&mut self) -> Result<(), BlockError> {
        self.reading_back = true;
        Ok(())
    }
}

fn prepared() -> (MemoryDevice, VaultPlan) {
    let mut device = MemoryDevice::new(256 << 20, 512).unwrap();
    let ids = Ids::from_seed(b"test");
    let boot = VaultBoot::default();
    let plan = write_vault(&mut device, TableKind::Mbr, &ids, &boot, &|| false).unwrap();
    (device, plan)
}

fn adding(
    device: &mut dyn BlockDevice,
    plan: &VaultPlan,
    stop: Option<Phase>,
) -> Result<String, JobError> {
    adding_checked(device, plan, None, stop)
}

fn adding_checked(
    device: &mut dyn BlockDevice,
    plan: &VaultPlan,
    expected_sha256: Option<&str>,
    stop: Option<Phase>,
) -> Result<String, JobError> {
    let image = vec![7u8; 2 << 20];
    let new = super::edit::NewImage {
        name: "ubuntu.iso",
        size: image.len() as u64,
        location: true,
        expected_sha256,
    };
    super::edit::add_and_verify(
        device,
        plan,
        &new,
        &mut image.as_slice(),
        &mut |progress: &Progress| match stop {
            Some(phase) if phase == progress.phase => Control::Cancel,
            _ => Control::Continue,
        },
    )
}

#[test]
fn a_cancelled_add_says_what_the_vault_holds() {
    let (mut device, plan) = prepared();
    let copying = adding(&mut device, &plan, Some(Phase::Write))
        .err()
        .unwrap();
    assert_eq!(copying.code, Code::Cancelled);
    assert!(
        copying
            .message
            .contains("the vault holds what it held before"),
        "{}",
        copying.message
    );
    assert!(vault::images(&device, &plan).unwrap().is_empty());
    let reading = adding(&mut device, &plan, Some(Phase::Verify))
        .err()
        .unwrap();
    assert_eq!(reading.code, Code::Cancelled, "{}", reading.message);
    assert!(
        reading
            .message
            .contains("ubuntu.iso is on the vault, not verified"),
        "{}",
        reading.message
    );
    assert_eq!(vault::images(&device, &plan).unwrap().len(), 1);
}

#[test]
fn an_image_changed_since_its_hash_check_does_not_stay_on_the_vault() {
    let (mut device, plan) = prepared();
    let copied = adding(&mut device, &plan, None).unwrap();
    vault::remove_image(&mut device, &plan, "ubuntu.iso").unwrap();
    let before = device.as_bytes().to_vec();

    let other = "a".repeat(64);
    let error = adding_checked(&mut device, &plan, Some(&other), None)
        .err()
        .unwrap();
    assert_eq!(error.code, Code::VerifyMismatch, "{}", error.message);
    assert!(
        error.message.contains("the image changed") && error.message.contains(&copied),
        "{}",
        error.message
    );
    assert!(vault::images(&device, &plan).unwrap().is_empty());
    let first = usize::try_from(plan.vault.first_lba).unwrap() * 512;
    assert!(device.as_bytes()[..first] == before[..first]);

    let signed = copied.to_ascii_uppercase();
    let added = adding_checked(&mut device, &plan, Some(&signed), None);
    assert_eq!(added.ok(), Some(copied));
}

#[test]
fn a_drive_lost_while_reading_back_is_not_said_to_differ() {
    for (altered, code, said) in [
        (false, Code::WriteFailed, "unplugged"),
        (true, Code::VerifyMismatch, "differs"),
    ] {
        let (inner, plan) = prepared();
        let mut device = Unplugged {
            inner,
            reading_back: false,
            altered,
        };
        let error = adding(&mut device, &plan, None).err().unwrap();
        assert_eq!(error.code, code, "{}", error.message);
        assert!(error.message.contains(said), "{}", error.message);
        assert!(!error.message.contains("during the write"));
    }
}

#[test]
fn an_image_the_vault_does_not_start_names_the_one_to_take() {
    use super::edit::not_started;
    let families = vault::default_families();
    let said = |name: &str, label: &str| not_started(name, label, &families).message;
    assert_eq!(
        said("debian-13.8.0-amd64-netinst.iso", "Debian 13.8.0 amd64 n"),
        "debian-13.8.0-amd64-netinst.iso: the vault does not start this image; for this system it starts Debian live"
    );
    assert!(said("image.iso", "Fedora-S-dvd-x86_64-43").ends_with("it starts Fedora live"));
    for unknown in ["FreeBSD-aarch64.iso", "linux-live-installer.iso"] {
        let listed = said(unknown, "");
        assert!(listed.contains("it starts Debian live, "), "{listed}");
        assert_eq!(listed.matches("Ubuntu,").count(), 1, "{listed}");
    }
}

fn key(size_bytes: u64) -> bonk_hal::Disk {
    bonk_hal::Disk {
        id: "usb-a".to_owned(),
        path: "/dev/sdz".to_owned(),
        model: "Key".to_owned(),
        serial: Some("S1".to_owned()),
        size_bytes,
        bus: bonk_hal::Bus::Usb,
        kind: bonk_hal::DiskKind::Physical,
        removable_flag: true,
        logical_block_size: None,
        location: None,
        fs_type: None,
        holders: Vec::new(),
        partitions: Vec::new(),
    }
}

#[test]
fn a_drive_lost_while_its_update_is_read_back_is_not_said_to_differ() {
    let boot = VaultBoot {
        files: vault::boot_files(
            &[("x86_64", b"MZ next".to_vec())],
            &vault::default_families(),
        )
        .unwrap(),
        bios: None,
    };
    let size = prepared().0.size();
    let io = crate::job::types::Io {
        prepare: Box::new(|_, _, _| Ok(())),
        unmount: Box::new(|_, _| Ok(Vec::new())),
        open_node: Box::new(move |_, _, _| {
            Ok(bonk_hal::OpenedDisk {
                device: Box::new(Unplugged {
                    inner: prepared().0,
                    reading_back: false,
                    altered: false,
                }),
                disk: key(size),
                others: Vec::new(),
            })
        }),
        cancelled: Box::new(|| false),
        ..crate::job::types::Io::default()
    };
    let enumerate = || Ok(vec![key(size)]);
    let deps = Deps {
        enumerate: &enumerate,
        io: &io,
    };
    let job = VaultUpdateJob {
        target: Target::Disk("usb-a".to_owned()),
        boot,
        grub: None,
        options: bonk_hal::FilterOptions::default(),
        trace_io: None,
        dry_run: false,
        yes: true,
        force: false,
        elevation: bonk_hal::Elevation::Never,
    };
    let error = vault_update(&job, &deps, &mut |_| Control::Continue)
        .err()
        .unwrap();
    assert_eq!(error.code, Code::WriteFailed, "{}", error.message);
    assert!(error.message.contains("unplugged"), "{}", error.message);
}
