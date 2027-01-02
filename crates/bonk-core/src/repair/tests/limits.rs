// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn outcome(mut disk: Vec<u8>, damaged_header: usize) -> Result<String, BlockError> {
    disk[damaged_header * 512 + 40] ^= 0xFF;
    let mut dev = MemoryDevice::from_bytes(disk.clone(), 512)?;
    let outcome = match repair_gpt(&mut dev) {
        Ok(_) => "repaired".to_owned(),
        Err(error) => {
            assert!(dev.as_bytes() == disk, "{error}");
            format!("{error:?}")
        }
    };
    Ok(outcome)
}

#[test]
fn partition_may_end_right_before_the_backup_table() -> Result<(), BlockError> {
    for (last, expected) in [(4062, "repaired"), (4063, "TooSmall")] {
        for damaged in [1, 4095] {
            let disk = gpt_image(4096, &[(2048, last, LINUX, "x")]);
            assert_eq!(outcome(disk, damaged)?, expected, "{last} {damaged}");
        }
    }
    Ok(())
}

#[test]
fn partition_may_start_right_after_the_primary_table() -> Result<(), BlockError> {
    for (first, expected) in [(34, "repaired"), (33, "PartitionOverTable")] {
        let disk = gpt_image(4096, &[(first, 4000, LINUX, "x")]);
        assert_eq!(outcome(disk, 1)?, expected, "{first}");
    }
    Ok(())
}

fn with_entries_of(size: usize, first: u64, last: u64) -> Vec<u8> {
    let parts = [(2048, 2559, ESP, "EFI"), (first, last, LINUX, "x")];
    let mut disk = gpt_image(4096, &parts);
    for (header, table) in [(1, 2), (4095, 4063)] {
        let second = table * 512 + 128;
        let moved = disk[second..second + 128].to_vec();
        disk[second..second + 128].fill(0);
        disk[table * 512 + size..][..128].copy_from_slice(&moved);
        put_u32(&mut disk, header * 512 + 80, (128 * 128 / size) as u32);
        put_u32(&mut disk, header * 512 + 84, size as u32);
        reseal(&mut disk, header as u64);
    }
    disk
}

#[test]
fn entries_longer_than_usual_are_all_guarded() -> Result<(), BlockError> {
    for size in [136, 256, 264] {
        for (first, last, expected) in [
            (34, 1000, "repaired"),
            (33, 1000, "PartitionOverTable"),
            (2560, 4062, "repaired"),
            (2560, 4063, "TooSmall"),
        ] {
            let disk = with_entries_of(size, first, last);
            assert_eq!(outcome(disk, 1)?, expected, "{size} {first} {last}");
        }
    }
    Ok(())
}

#[test]
fn bytes_after_the_last_entry_are_kept() -> Result<(), BlockError> {
    let mut disk = with_entries_of(264, 2560, 4000);
    disk[34 * 512 - 1] = 1;
    assert_eq!(outcome(disk, 1)?, "Occupied(\"data at its start\")");
    Ok(())
}
