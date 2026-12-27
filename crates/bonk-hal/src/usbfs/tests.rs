// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn serial_read_from_a_string_descriptor() {
    let mut descriptor = vec![0, 3];
    for unit in "AA01 ".encode_utf16() {
        descriptor.extend(unit.to_le_bytes());
    }
    descriptor[0] = descriptor.len() as u8;
    assert_eq!(string_of(&descriptor).as_deref(), Some("AA01"));
    let mut padded = descriptor.clone();
    padded.extend([b'Z', 0]);
    assert_eq!(string_of(&padded).as_deref(), Some("AA01"));
    assert_eq!(string_of(&[2, 3]), None);
    assert_eq!(string_of(&[4, 2, b'A', 0]), None);
    assert_eq!(string_of(&[]), None);
    assert_eq!(string_of(&[4, 3, 0x00, 0xD8]), None);
}

fn storage_descriptor() -> Vec<u8> {
    storage_descriptor_of(SUBCLASS_SCSI)
}

fn storage_descriptor_of(subclass: u8) -> Vec<u8> {
    let mut bytes = vec![18, 1];
    bytes.extend([0; 16]);
    bytes.extend([9, 2, 32, 0, 1, 1, 0, 0x80, 50]);
    bytes.extend([
        9,
        4,
        3,
        0,
        2,
        CLASS_STORAGE,
        subclass,
        PROTOCOL_BULK_ONLY,
        0,
    ]);
    bytes.extend([7, 5, 0x81, 2, 0, 2, 0]);
    bytes.extend([7, 5, 0x02, 2, 0, 2, 0]);
    bytes
}

#[test]
fn finds_the_interface_and_its_two_endpoints() {
    assert_eq!(
        find_storage_interface(&storage_descriptor()),
        Some(StorageInterface {
            number: 3,
            endpoint_in: 0x81,
            endpoint_out: 0x02
        })
    );
}

#[test]
fn skips_another_class_and_takes_the_next_storage() {
    let mut bytes = vec![9, 4, 0, 0, 1, 3, 1, 1, 0];
    bytes.extend([7, 5, 0x83, 3, 8, 0, 10]);
    bytes.extend(storage_descriptor());
    assert_eq!(find_storage_interface(&bytes).map(|i| i.number), Some(3));
}

#[test]
fn refuses_uas_a_missing_endpoint_and_truncated_descriptors() {
    let uas = [9, 4, 0, 0, 2, CLASS_STORAGE, SUBCLASS_SCSI, 0x62, 0];
    assert_eq!(find_storage_interface(&uas), None);
    let full = storage_descriptor();
    assert_eq!(find_storage_interface(&full[..full.len() - 7]), None);
    assert_eq!(find_storage_interface(&full[..full.len() - 3]), None);
    assert_eq!(find_storage_interface(&[0, 0]), None);
    assert_eq!(find_storage_interface(&[]), None);
}

#[cfg(target_pointer_width = "64")]
#[test]
fn kernel_call_numbers() {
    assert_eq!(USBDEVFS_CONTROL, 0xC018_5500);
    assert_eq!(USBDEVFS_BULK, 0xC018_5502);
    assert_eq!(USBDEVFS_CLAIMINTERFACE, 0x8004_550F);
    assert_eq!(USBDEVFS_RELEASEINTERFACE, 0x8004_5510);
    assert_eq!(USBDEVFS_IOCTL, 0xC010_5512);
    assert_eq!(USBDEVFS_CLEAR_HALT, 0x8004_5515);
    assert_eq!(USBDEVFS_DISCONNECT, 0x5516);
    assert_eq!(USBDEVFS_CONNECT, 0x5517);
}

#[test]
fn out_of_memory_the_transfer_restarts_smaller_and_so_does_the_rest() -> io::Result<()> {
    let mut limit = TRANSFER_START;
    let mut sizes = Vec::new();
    let done = with_shrinking_limit(&mut limit, 1 << 20, |size| {
        sizes.push(size);
        if size > 64 << 10 {
            Err(io::Error::from_raw_os_error(libc::ENOMEM))
        } else {
            Ok(size)
        }
    })?;
    assert_eq!(sizes, [256 << 10, 128 << 10, 64 << 10]);
    assert_eq!((done, limit), (64 << 10, 64 << 10));
    Ok(())
}

#[test]
fn receive_out_of_memory_continues_smaller() -> io::Result<()> {
    let mut limit = TRANSFER_START;
    let mut asked = Vec::new();
    let done = receive_chained(1 << 20, &mut limit, |_, size| {
        asked.push(size);
        if size > 128 << 10 {
            Err(io::Error::from_raw_os_error(libc::ENOMEM))
        } else {
            Ok(size)
        }
    })?;
    assert_eq!(done, 1 << 20);
    assert_eq!(limit, 128 << 10);
    assert_eq!(asked.iter().filter(|size| **size == 128 << 10).count(), 8);
    Ok(())
}

#[test]
fn short_packet_ends_the_receive() -> io::Result<()> {
    let mut limit = TRANSFER_START;
    let mut transfers = 0;
    let done = receive_chained(1 << 20, &mut limit, |done, size| {
        transfers += 1;
        Ok(if done == 0 { size } else { 13 })
    })?;
    assert_eq!((done, transfers), (TRANSFER_START + 13, 2));
    Ok(())
}

#[test]
fn at_the_smallest_size_out_of_memory_is_reported() {
    let mut limit = TRANSFER_MIN;
    let result = with_shrinking_limit(&mut limit, 1 << 20, |_| {
        Err(io::Error::from_raw_os_error(libc::ENOMEM))
    });
    assert!(result.is_err());
}

#[test]
fn another_error_reduces_nothing() {
    let mut limit = TRANSFER_START;
    let result = with_shrinking_limit(&mut limit, 1 << 20, |_| {
        Err(io::Error::from_raw_os_error(libc::EPIPE))
    });
    assert!(result.is_err());
    assert_eq!(limit, TRANSFER_START);
}

#[test]
fn system_errors_keep_their_meaning() {
    let error = |code| bulk_error(io::Error::from_raw_os_error(code));
    assert!(matches!(error(libc::EPIPE), BulkError::Stall));
    assert!(matches!(error(libc::ENODEV), BulkError::Disconnected));
    assert!(matches!(error(libc::EIO), BulkError::Other(_)));
}

#[test]
fn takes_the_storage_subclasses_of_burners_and_no_other() {
    for subclass in [SUBCLASS_MMC, SUBCLASS_SFF_8070I] {
        let found = find_storage_interface(&storage_descriptor_of(subclass));
        assert_eq!(found.map(|i| i.number), Some(3), "{subclass}");
    }
    for subclass in [0x01, 0x04] {
        assert_eq!(
            find_storage_interface(&storage_descriptor_of(subclass)),
            None
        );
    }
}
