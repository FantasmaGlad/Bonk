// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::os::unix::fs::symlink;

use super::*;

#[test]
fn nvme_system_disk_is_excluded() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    let disks = enumerate(&fake.roots())?;
    assert_eq!(disks.len(), 1);
    let nvme = &disks[0];
    assert_eq!(nvme.bus, Bus::Nvme);
    assert_eq!(nvme.kind, DiskKind::Physical);
    assert_eq!(nvme.size_bytes, 1_000_215_216 * 512);
    assert_eq!(nvme.model, "SAMSUNG MZVL2512HDJD-00BH1");
    assert_eq!(nvme.serial.as_deref(), Some("S6Z4"));
    assert_eq!(nvme.id, "nvme-SAMSUNG_MZVL2512HDJD-00BH1_S6Z4");
    let [esp, root] = nvme.partitions.as_slice() else {
        return Err(format!("two partitions expected: {:?}", nvme.partitions).into());
    };
    assert!(esp.is_active_esp && !esp.is_system_volume);
    assert_eq!(esp.mount_points, ["/boot/efi"]);
    assert!(root.is_system_volume && !root.is_active_esp);
    let Eligibility::Excluded { reasons } = verdict(nvme) else {
        return Err("the system disk must be excluded".into());
    };
    assert!(reasons.contains(&Exclusion::SystemVolume {
        partition: "/dev/nvme0n1p2".to_owned()
    }));
    assert!(reasons.contains(&Exclusion::ActiveEsp {
        partition: "/dev/nvme0n1p1".to_owned()
    }));
    Ok(())
}

#[test]
fn usb_key_mounted_by_the_user_is_offered() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    usb_stick(&fake)?;
    let mut info = fs::read_to_string(fake.base().join("proc/self/mountinfo"))?;
    info.push_str("90 44 8:17 / /run/media/alice/KEY rw,nosuid shared:2 - vfat /dev/sdb1 rw\n");
    fake.mountinfo(&info)?;
    let disks = enumerate(&fake.roots())?;
    let usb = find(&disks, "/dev/sdb")?;
    assert_eq!(usb.bus, Bus::Usb);
    assert!(usb.removable_flag);
    assert_eq!(usb.model, "SanDisk Cruzer Blade");
    assert_eq!(usb.id, "usb-SanDisk_Cruzer_Blade_4C530001-0:0");
    assert_eq!(usb.partitions[0].label.as_deref(), Some("KEY"));
    assert_eq!(usb.partitions[0].mount_points, ["/run/media/alice/KEY"]);
    assert_eq!(usb.logical_block_size, Some(512));
    assert_eq!(
        usb.location.as_deref(),
        Some("pci-0000:00:14.0-usb-0:2:1.0-scsi-0:0:0:0")
    );
    assert!(verdict(usb).is_writable());
    Ok(())
}

#[test]
fn zero_byte_device_is_hidden() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    fake.disk("loop25", "devices/virtual/block/loop25", "7:25", 0, &[])?;
    let disks = enumerate(&fake.roots())?;
    let empty = find(&disks, "/dev/loop25")?;
    let options = FilterOptions {
        allow_virtual: true,
        ..FilterOptions::default()
    };
    assert_eq!(
        crate::safety::evaluate(empty, options),
        Eligibility::Hidden {
            reason: crate::safety::HiddenReason::NoMedium
        }
    );
    Ok(())
}

#[test]
fn unmounted_usb_key_is_offered() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    usb_stick(&fake)?;
    let disks = enumerate(&fake.roots())?;
    assert!(verdict(find(&disks, "/dev/sdb")?).is_writable());
    Ok(())
}

#[test]
fn file_system_on_the_whole_disk_stays_visible() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    fake.disk(
        "sdc",
        &USB_PATH.replace("sdb", "sdc"),
        "8:32",
        2_048_000,
        &[],
    )?;
    fake.udev("8:32", "E:ID_FS_TYPE=ext4\n")?;
    let mut info = fs::read_to_string(fake.base().join("proc/self/mountinfo"))?;
    info.push_str("91 44 8:32 / /mnt/key rw - ext4 /dev/sdc rw\n");
    fake.mountinfo(&info)?;
    let disks = enumerate(&fake.roots())?;
    let sdc = find(&disks, "/dev/sdc")?;
    assert!(sdc.partitions.len() == 1 && sdc.partitions[0].path == "/dev/sdc");
    assert_eq!(sdc.partitions[0].mount_points, ["/mnt/key"]);
    assert!(!verdict(sdc).is_writable());
    Ok(())
}

#[test]
fn a_mount_of_the_whole_disk_counts_beside_its_partitions() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    usb_stick(&fake)?;
    let info = fs::read_to_string(fake.base().join("proc/self/mountinfo"))?;
    let mounted = |on: &str| -> Result<Vec<Disk>, Box<dyn Error>> {
        fake.mountinfo(&format!(
            "{info}93 44 8:16 / {on} ro - iso9660 /dev/sdb ro\n"
        ))?;
        Ok(enumerate(&fake.roots())?)
    };
    let by_user = mounted("/run/media/u/LIVE")?;
    let key = find(&by_user, "/dev/sdb")?;
    assert_eq!(crate::target::mount_points(key), ["/run/media/u/LIVE"]);
    assert!(verdict(key).is_writable());
    let by_system = mounted("/run/live/medium")?;
    assert!(!verdict(find(&by_system, "/dev/sdb")?).is_writable());
    Ok(())
}

#[test]
fn btrfs_mount_found_by_its_source() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    usb_stick(&fake)?;
    fs::create_dir_all(fake.base().join("dev/disk/by-uuid"))?;
    fs::write(fake.base().join("dev/sdb1"), "")?;
    symlink("../../sdb1", fake.base().join("dev/disk/by-uuid/abcd"))?;
    let mut info = fs::read_to_string(fake.base().join("proc/self/mountinfo"))?;
    info.push_str("92 44 0:50 /subvolume /mnt/data rw - btrfs /dev/disk/by-uuid/abcd rw\n");
    fake.mountinfo(&info)?;
    let disks = enumerate(&fake.roots())?;
    let usb = find(&disks, "/dev/sdb")?;
    assert_eq!(usb.partitions[0].mount_points, ["/mnt/data"]);
    assert!(!verdict(usb).is_writable());
    Ok(())
}

#[test]
fn mount_point_with_a_space() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    usb_stick(&fake)?;
    let mut info = fs::read_to_string(fake.base().join("proc/self/mountinfo"))?;
    info.push_str("90 44 8:17 / /run/media/alice/MY\\040KEY rw - vfat /dev/sdb1 rw\n");
    fake.mountinfo(&info)?;
    let disks = enumerate(&fake.roots())?;
    assert_eq!(
        find(&disks, "/dev/sdb")?.partitions[0].mount_points,
        ["/run/media/alice/MY KEY"]
    );
    Ok(())
}

#[test]
fn open_encrypted_volume_is_stacked() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    usb_stick(&fake)?;
    fake.udev("8:17", "E:ID_FS_TYPE=crypto_LUKS\n")?;
    fs::write(
        fake.base()
            .join("sys")
            .join(USB_PATH)
            .join("sdb1/holders/dm-0"),
        "",
    )?;
    let disks = enumerate(&fake.roots())?;
    let usb = find(&disks, "/dev/sdb")?;
    assert_eq!(usb.partitions[0].holders, ["dm-0"]);
    assert!(!verdict(usb).is_writable());
    Ok(())
}

#[test]
fn active_swap_detected_even_without_udev_signature() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    usb_stick(&fake)?;
    fake.udev("8:17", "")?;
    fs::write(fake.base().join("dev/sdb1"), "")?;
    fake.put(
        "proc/swaps",
        "Filename\tType\tSize\tUsed\tPriority\n/dev/sdb1\tpartition\t1024\t0\t-2\n",
    )?;
    let disks = enumerate(&fake.roots())?;
    let usb = find(&disks, "/dev/sdb")?;
    assert_eq!(usb.partitions[0].fs_type.as_deref(), Some("swap"));
    assert!(!verdict(usb).is_writable());
    Ok(())
}

#[test]
fn sata_disk_and_sd_card() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    fake.disk("sda", SATA_PATH, "8:0", 1_953_525_168, &[])?;
    let sd = "devices/pci0000:00/0000:00:1a.0/mmc_host/mmc0/mmc0:0001/block/mmcblk0";
    fake.disk(
        "mmcblk0",
        sd,
        "179:0",
        31_116_288,
        &[("device/type", "SD\n")],
    )?;
    let emmc = "devices/platform/mmc_host/mmc1/mmc1:0001/block/mmcblk1";
    fake.disk(
        "mmcblk1",
        emmc,
        "179:8",
        15_269_888,
        &[("device/type", "MMC\n")],
    )?;
    let disks = enumerate(&fake.roots())?;
    assert_eq!(find(&disks, "/dev/sda")?.bus, Bus::Sata);
    assert_eq!(find(&disks, "/dev/mmcblk0")?.bus, Bus::Sd);
    assert_eq!(find(&disks, "/dev/mmcblk1")?.bus, Bus::Unknown);
    assert!(verdict(find(&disks, "/dev/mmcblk0")?).is_writable());
    assert!(!verdict(find(&disks, "/dev/mmcblk1")?).is_writable());
    Ok(())
}

#[test]
fn virtual_and_stacked_disks() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    for (name, devnum) in [("loop0", "7:0"), ("zram0", "251:0"), ("nbd0", "43:0")] {
        fake.disk(
            name,
            &format!("devices/virtual/block/{name}"),
            devnum,
            2048,
            &[],
        )?;
    }
    for (name, devnum) in [
        ("dm-0", "253:0"),
        ("md127", "9:127"),
        ("sr0", "11:0"),
        ("ram0", "1:0"),
    ] {
        fake.disk(
            name,
            &format!("devices/virtual/block/{name}"),
            devnum,
            2048,
            &[],
        )?;
    }
    let disks = enumerate(&fake.roots())?;
    let names: Vec<&str> = disks.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(
        names,
        ["/dev/loop0", "/dev/nbd0", "/dev/nvme0n1", "/dev/zram0"]
    );
    assert_eq!(find(&disks, "/dev/loop0")?.kind, DiskKind::Loop);
    assert_eq!(find(&disks, "/dev/zram0")?.kind, DiskKind::Zram);
    assert_eq!(find(&disks, "/dev/nbd0")?.kind, DiskKind::HostVirtual);
    assert_eq!(find(&disks, "/dev/loop0")?.bus, Bus::Virtual);
    assert_eq!(find(&disks, "/dev/loop0")?.id, "dev-loop0");
    Ok(())
}

#[test]
fn hidden_nvme_is_ignored() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    fake.disk(
        "nvme0c0n1",
        "devices/pci0000:00/nvme/nvme0/nvme0c0n1",
        "259:9",
        2048,
        &[("hidden", "1\n")],
    )?;
    assert_eq!(enumerate(&fake.roots())?.len(), 1);
    Ok(())
}

#[test]
fn natural_sort_of_disks() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    for (i, name) in ["loop10", "loop2", "loop1"].iter().enumerate() {
        fake.disk(
            name,
            &format!("devices/virtual/block/{name}"),
            &format!("7:{i}"),
            8,
            &[],
        )?;
    }
    let disks = enumerate(&fake.roots())?;
    let names: Vec<&str> = disks.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(
        names,
        ["/dev/loop1", "/dev/loop2", "/dev/loop10", "/dev/nvme0n1"]
    );
    Ok(())
}
