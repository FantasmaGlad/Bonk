// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::error::Error;
use std::fs;

use super::mounts::unescape_octal;
use super::testing::FakeRoot;
use super::*;
use crate::image::Access;
use crate::safety::{Eligibility, Exclusion, FilterOptions, evaluate};
use crate::target::{TargetIdentity, reverify};

mod filter;
mod sources;

const NVME_PATH: &str = "devices/pci0000:00/0000:00:02.4/0000:02:00.0/nvme/nvme0/nvme0n1";

const USB_PATH: &str =
    "devices/pci0000:00/0000:00:14.0/usb1/1-1/1-1:1.0/host6/target6:0:0/6:0:0:0/block/sdb";
const SATA_PATH: &str = "devices/pci0000:00/0000:00:17.0/ata1/host0/target0:0:0/0:0:0:0/block/sda";

fn desktop(fake: &FakeRoot) -> Result<(), Box<dyn Error>> {
    fake.disk(
        "nvme0n1",
        NVME_PATH,
        "259:0",
        1_000_215_216,
        &[("device/model", "SAMSUNG MZVL2512HDJD-00BH1       \n")],
    )?;
    fake.partition(NVME_PATH, "nvme0n1p1", 1, "259:1", 2_097_152)?;
    fake.partition(NVME_PATH, "nvme0n1p2", 2, "259:2", 997_000_000)?;
    fake.udev(
        "259:0",
        "S:disk/by-id/nvme-eui.002538bc31bf297e\nS:disk/by-id/nvme-SAMSUNG_MZVL2512HDJD-00BH1_S6Z4\nS:disk/by-id/nvme-SAMSUNG_MZVL2512HDJD-00BH1_S6Z4_1\nE:ID_SERIAL_SHORT=S6Z4\nE:ID_MODEL=SAMSUNG MZVL2512HDJD-00BH1\n",
    )?;
    fake.udev(
        "259:1",
        "E:ID_FS_TYPE=vfat\nE:ID_PART_ENTRY_TYPE=c12a7328-f81f-11d2-ba4b-00a0c93ec93b\n",
    )?;
    fake.udev("259:2", "E:ID_FS_TYPE=ext4\n")?;
    fake.mountinfo(
        "44 1 259:2 / / rw,noatime shared:1 - ext4 /dev/nvme0n1p2 rw,commit=60\n\
         64 44 259:1 / /boot/efi rw,relatime shared:134 - vfat /dev/nvme0n1p1 rw,fmask=0022\n\
         34 44 0:29 / /run rw,nosuid,nodev shared:13 - tmpfs tmpfs rw,size=3017756k\n",
    )
}

fn usb_stick(fake: &FakeRoot) -> Result<(), Box<dyn Error>> {
    fake.disk(
        "sdb",
        USB_PATH,
        "8:16",
        31_260_672,
        &[
            ("removable", "1\n"),
            ("queue/logical_block_size", "512\n"),
            ("device/vendor", "SanDisk \n"),
            ("device/model", "Cruzer Blade    \n"),
        ],
    )?;
    fake.partition(USB_PATH, "sdb1", 1, "8:17", 31_258_624)?;
    fake.udev(
        "8:16",
        "S:disk/by-id/usb-SanDisk_Cruzer_Blade_4C530001-0:0\nE:ID_SERIAL_SHORT=4C530001\nE:ID_BUS=usb\nE:ID_PATH=pci-0000:00:14.0-usb-0:2:1.0-scsi-0:0:0:0\n",
    )?;
    fake.udev("8:17", "E:ID_FS_TYPE=vfat\nE:ID_FS_LABEL=KEY\n")
}

fn twin_stick(fake: &FakeRoot, id_path: &str) -> Result<(), Box<dyn Error>> {
    let path = USB_PATH.replace("1-1", "1-2").replace("sdb", "sdc");
    fake.disk("sdc", &path, "8:32", 31_260_672, &[("removable", "1\n")])?;
    fake.udev(
        "8:32",
        &format!("S:disk/by-id/usb-SanDisk_Cruzer_Blade_4C530001-0:0\nE:ID_SERIAL_SHORT=4C530001\nE:ID_BUS=usb\n{id_path}"),
    )
}

#[test]
fn two_keys_with_one_serial_keep_an_identifier_each() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("twins")?;
    usb_stick(&fake)?;
    let alone = enumerate(&fake.roots())?;
    assert_eq!(alone[0].id, "usb-SanDisk_Cruzer_Blade_4C530001-0:0");

    twin_stick(
        &fake,
        "E:ID_PATH=pci-0000:00:14.0-usb-0:3:1.0-scsi-0:0:0:0\n",
    )?;
    let disks = enumerate(&fake.roots())?;
    assert_eq!(
        find(&disks, "/dev/sdb")?.id,
        "usb-SanDisk_Cruzer_Blade_4C530001-0:0-pci-0000:00:14.0-usb-0:2:1.0-scsi-0:0:0:0"
    );
    assert_eq!(
        find(&disks, "/dev/sdc")?.id,
        "usb-SanDisk_Cruzer_Blade_4C530001-0:0-pci-0000:00:14.0-usb-0:3:1.0-scsi-0:0:0:0"
    );

    let unplaced = FakeRoot::new("twins-unplaced")?;
    usb_stick(&unplaced)?;
    twin_stick(&unplaced, "")?;
    let disks = enumerate(&unplaced.roots())?;
    assert_eq!(
        find(&disks, "/dev/sdc")?.id,
        "usb-SanDisk_Cruzer_Blade_4C530001-0:0-sdc"
    );
    Ok(())
}

fn writable(disks: &[Disk], path: &str) -> Result<bool, Box<dyn Error>> {
    let expected = TargetIdentity::from(find(disks, path)?);
    Ok(reverify(
        &expected,
        disks,
        FilterOptions::default(),
        Access::ReadWrite,
    )
    .is_ok())
}

fn slot(fake: &FakeRoot, id_path: &str) -> Result<(), Box<dyn Error>> {
    let path = USB_PATH.replace("sdb", "sdc");
    fake.disk("sdc", &path, "8:32", 31_260_672, &[("removable", "1\n")])?;
    fake.udev(
        "8:32",
        &format!("S:disk/by-id/usb-SanDisk_Cruzer_Blade_4C530001-0:1\nE:ID_SERIAL_SHORT=4C530001\n{id_path}"),
    )
}

#[test]
fn a_usb_2_and_a_usb_3_port_of_one_number_are_two_ports() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("twins-usb-revision")?;
    usb_stick(&fake)?;
    fake.udev(
        "8:16",
        "S:disk/by-id/usb-SanDisk_Cruzer_Blade_4C530001-0:0\nE:ID_SERIAL_SHORT=4C530001\nE:ID_PATH=pci-0000:00:14.0-usb-0:2:1.0-scsi-0:0:0:0\nE:ID_PATH_WITH_USB_REVISION=pci-0000:00:14.0-usbv2-0:2:1.0-scsi-0:0:0:0\n",
    )?;
    twin_stick(
        &fake,
        "E:ID_PATH=pci-0000:00:14.0-usb-0:2:1.0-scsi-0:0:0:0\nE:ID_PATH_WITH_USB_REVISION=pci-0000:00:14.0-usbv3-0:2:1.0-scsi-0:0:0:0\n",
    )?;
    let disks = enumerate(&fake.roots())?;
    assert_eq!(
        find(&disks, "/dev/sdb")?.id,
        "usb-SanDisk_Cruzer_Blade_4C530001-0:0-pci-0000:00:14.0-usbv2-0:2:1.0-scsi-0:0:0:0"
    );
    assert_eq!(
        find(&disks, "/dev/sdc")?.id,
        "usb-SanDisk_Cruzer_Blade_4C530001-0:0-pci-0000:00:14.0-usbv3-0:2:1.0-scsi-0:0:0:0"
    );
    assert!(writable(&disks, "/dev/sdb")? && writable(&disks, "/dev/sdc")?);
    Ok(())
}

#[test]
fn two_keys_udev_puts_on_one_port_are_listed_apart_and_not_written() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("twins-one-path")?;
    usb_stick(&fake)?;
    twin_stick(
        &fake,
        "E:ID_PATH=pci-0000:00:14.0-usb-0:2:1.0-scsi-0:0:0:0\n",
    )?;
    let disks = enumerate(&fake.roots())?;
    for name in ["sdb", "sdc"] {
        let path = format!("/dev/{name}");
        assert_eq!(
            find(&disks, &path)?.id,
            format!(
                "usb-SanDisk_Cruzer_Blade_4C530001-0:0-pci-0000:00:14.0-usb-0:2:1.0-scsi-0:0:0:0-{name}"
            )
        );
        assert!(!writable(&disks, &path)?);
    }
    Ok(())
}

#[test]
fn the_slots_of_a_card_reader_are_places_of_their_own() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("twins-slots")?;
    usb_stick(&fake)?;
    slot(
        &fake,
        "E:ID_PATH=pci-0000:00:14.0-usb-0:2:1.0-scsi-0:0:0:1\n",
    )?;
    let disks = enumerate(&fake.roots())?;
    assert_eq!(
        find(&disks, "/dev/sdc")?.id,
        "usb-SanDisk_Cruzer_Blade_4C530001-0:1"
    );
    assert!(writable(&disks, "/dev/sdb")? && writable(&disks, "/dev/sdc")?);

    let unplaced = FakeRoot::new("twins-slots-unplaced")?;
    usb_stick(&unplaced)?;
    slot(&unplaced, "")?;
    let disks = enumerate(&unplaced.roots())?;
    assert!(!writable(&disks, "/dev/sdb")? && !writable(&disks, "/dev/sdc")?);
    Ok(())
}

fn verdict(disk: &Disk) -> Eligibility {
    evaluate(disk, FilterOptions::default())
}

fn find<'a>(disks: &'a [Disk], path: &str) -> Result<&'a Disk, Box<dyn Error>> {
    disks
        .iter()
        .find(|d| d.path == path)
        .ok_or_else(|| format!("disk {path} missing from {disks:?}").into())
}
