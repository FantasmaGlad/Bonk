// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const SECTORS: usize = 4096;
const LINUX_MBR: u8 = 0x83;

fn put(disk: &mut [u8], at: usize, bytes: &[u8]) {
    disk[at..at + bytes.len()].copy_from_slice(bytes);
}

fn mbr_entry(disk: &mut [u8], index: usize, kind: u8, first: u32, sectors: u32) {
    let at = 446 + index * 16;
    disk[at + 4] = kind;
    put_u32(disk, at + 8, first);
    put_u32(disk, at + 12, sectors);
    put(disk, 510, &[0x55, 0xAA]);
}

fn overwritten(sectors: usize, marks: &[(usize, &[u8])]) -> Vec<u8> {
    let mut disk = image();
    disk[..sectors * 512].fill(0);
    for (at, bytes) in marks {
        put(&mut disk, *at, bytes);
    }
    disk
}

fn boot_sector(name: &[u8]) -> Vec<u8> {
    let mut boot = vec![0u8; 512];
    put(&mut boot, 0, &[0xEB, 0x58, 0x90]);
    put(&mut boot, 3, name);
    put(&mut boot, 510, &[0x55, 0xAA]);
    boot
}

fn refused(disk: Vec<u8>, what: &str) -> TestResult {
    let mut dev = MemoryDevice::from_bytes(disk.clone(), 512)?;
    assert!(needs_repair(&inspect(&dev)?), "{what}: nothing to repair");
    let why = repair_gpt(&mut dev).map_err(|error| error.to_string());
    assert!(
        matches!(&why, Err(why) if why.contains(what) && why.contains("the repair wrote nothing")),
        "{what}: {why:?}"
    );
    assert!(dev.as_bytes() == disk, "{what}: the disk changed");
    Ok(())
}

fn repaired(disk: Vec<u8>) -> TestResult {
    let mut dev = MemoryDevice::from_bytes(disk, 512)?;
    assert!(needs_repair(&inspect(&dev)?));
    repair_gpt(&mut dev)?;
    let after = inspect(&dev)?;
    assert!(!needs_repair(&after), "{:?}", codes(&after));
    assert_eq!(after.gpt.map(|gpt| gpt.entries.len()), Some(2));
    Ok(())
}

#[test]
fn volume_made_over_the_whole_disk_outlives_the_old_backup() -> TestResult {
    let mut partitioned = overwritten(40, &[(0, &boot_sector(b"mkfs.fat"))]);
    mbr_entry(&mut partitioned, 0, 0x0C, 0, SECTORS as u32);
    refused(partitioned, "an MBR partition")?;
    for (what, marks) in [
        ("data at its start", vec![(0, boot_sector(b"mkfs.fat"))]),
        ("an exFAT volume", vec![(0, boot_sector(b"EXFAT   "))]),
        ("an NTFS volume", vec![(0, boot_sector(b"NTFS    "))]),
        ("a BitLocker volume", vec![(0, boot_sector(b"-FVE-FS-"))]),
        ("a LUKS volume", vec![(0, b"LUKS\xBA\xBE\0\x02".to_vec())]),
        ("an XFS volume", vec![(0, b"XFSB".to_vec())]),
        ("an LVM volume", vec![(512, b"LABELONE".to_vec())]),
        ("an ext volume", vec![(1080, vec![0x53, 0xEF])]),
        ("a swap area", vec![(4086, b"SWAPSPACE2".to_vec())]),
        ("a RAID member", vec![(4096, vec![0xFC, 0x4E, 0x2B, 0xA9])]),
        ("an ISO 9660 volume", vec![(0x8000, b"\x01CD001".to_vec())]),
        ("a UDF volume", vec![(0x8000, b"\0BEA01".to_vec())]),
        ("a Btrfs volume", vec![(0x1_0040, b"_BHRfS_M".to_vec())]),
        ("data at its start", vec![(9000, vec![1])]),
    ] {
        let marks: Vec<(usize, &[u8])> = marks.iter().map(|(at, b)| (*at, b.as_slice())).collect();
        refused(overwritten(200, &marks), what)?;
    }
    Ok(())
}

#[test]
fn volume_made_behind_a_protective_mbr_is_kept() -> TestResult {
    for (what, at, bytes) in [
        ("a swap area", 4086, b"SWAPSPACE2".as_slice()),
        ("a RAID member", 4096, &[0xFC, 0x4E, 0x2B, 0xA9]),
        ("an LVM volume", 512, b"LABELONE"),
        ("data at its start", 8192, b"eGON.BT0"),
        ("data at its start", 512, b"boot code"),
    ] {
        let mut disk = image();
        disk[512..1024].fill(0);
        put(&mut disk, at, bytes);
        refused(disk, what)?;
    }
    Ok(())
}

#[test]
fn partition_the_backup_does_not_list_is_kept() -> TestResult {
    let mut disk = gpt_image(
        4096,
        &[
            (2048, 2559, ESP, "EFI"),
            (2560, 3000, LINUX, "root"),
            (3001, 4000, LINUX, "added"),
        ],
    );
    let added = (4096 - 33) * 512 + 2 * 128;
    disk[added..added + 128].fill(0);
    reseal(&mut disk, 4095);
    disk[512 + 40] ^= 0xFF;
    refused(disk, "data at its start")
}

fn hybrid(total: usize, first: u32, sectors: u32) -> Vec<u8> {
    let mut disk = image();
    disk[446..510].fill(0);
    mbr_entry(&mut disk, 0, 0xEF, 2048, 512);
    mbr_entry(&mut disk, 1, LINUX_MBR, first, sectors);
    disk.resize(total * 512, 0);
    disk
}

#[test]
fn mbr_partition_over_either_table_is_kept() -> TestResult {
    let table = 8192 - 33;
    refused(hybrid(8192, 4096, 8192 - 4096), "an MBR partition")?;
    refused(hybrid(8192, 4096, table + 1 - 4096), "an MBR partition")?;
    repaired(hybrid(8192, 4096, table - 4096))?;
    refused(hybrid(8192, 8191, 1), "an MBR partition")?;
    refused(hybrid(8192, 8191, u32::MAX), "an MBR partition")?;
    refused(hybrid(8192, 0, 2), "an MBR partition")?;
    refused(hybrid(8192, 1, 1), "an MBR partition")?;
    repaired(hybrid(8192, 0, 1))?;
    repaired(hybrid(8192, 2, 32))?;
    let restored = |first| {
        let mut disk = image();
        disk[512..1024].fill(0);
        mbr_entry(&mut disk, 1, LINUX_MBR, first, 1);
        disk
    };
    refused(restored(33), "an MBR partition")?;
    repaired(restored(34))
}

#[test]
fn volume_at_the_first_sector_of_a_table_that_reads_well_is_kept() -> TestResult {
    use crate::fat::Kind;
    use crate::fat::testing::small;
    let fat = small(Kind::Fat16, &[]).image;
    for (what, boot) in [
        ("a FAT volume", &fat[..512]),
        ("an exFAT volume", &boot_sector(b"EXFAT   ")),
        ("an NTFS volume", &boot_sector(b"NTFS    ")),
    ] {
        let mut disk = image();
        disk.resize(8192 * 512, 0);
        put(&mut disk, 0, boot);
        refused(disk.clone(), what)?;
        mbr_entry(&mut disk, 0, MBR_PROTECTIVE, 1, 4095);
        repaired(disk)?;
    }
    Ok(())
}

#[test]
fn iso_that_reaches_the_end_of_the_disk_is_kept() -> TestResult {
    let table = 8192 - 33;
    for (sectors, kept) in [(table, true), (table - 3, false)] {
        let mut disk = image();
        disk.resize(8192 * 512, 0);
        put(&mut disk, 0x8000, b"\x01CD001");
        put_u32(&mut disk, 0x8000 + 80, (sectors as u32).div_ceil(4));
        if kept {
            refused(disk, "an ISO 9660 volume")?;
        } else {
            repaired(disk)?;
        }
    }
    Ok(())
}

#[test]
fn erased_start_is_restored_from_the_backup() -> TestResult {
    repaired(overwritten(2, &[]))?;
    repaired(overwritten(2048, &[]))?;
    let mut flipped = image();
    for at in [512, 520, 1024, 1024 + 128 + 20, 1024 + 128 + 40] {
        flipped[at] ^= 1;
    }
    repaired(flipped)
}
