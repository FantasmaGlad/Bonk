// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use crate::block::MemoryDevice;
use crate::format::exfat::tree::*;
use crate::format::exfat::{ENTRY, NO_FAT_CHAIN};

fn volume() -> Volume<'static> {
    Volume {
        first_lba: 2048,
        sectors: (64 << 20) / 512,
        label: Some("KEY"),
        volume_id: 7,
    }
}

#[test]
fn two_names_equal_in_uppercase_are_refused() {
    let v = volume();
    let refused = layout(
        &v,
        512,
        &[NewFile::new("café.iso", 1), NewFile::new("CAFÉ.ISO", 1)],
        &[],
    );
    assert!(matches!(refused, Err(FormatError::Name(_))));
    assert!(layout(&v, 512, &[NewFile::new("a:b", 1)], &[]).is_err());
    assert!(
        layout(
            &v,
            512,
            &[NewFile::new("café.iso", 1), NewFile::new("cafe.iso", 1)],
            &[]
        )
        .is_ok()
    );
}

#[test]
fn entry_set_per_the_specification() {
    let upcase = upcase_map();
    let units: Vec<u16> = "Debian-13.iso".encode_utf16().collect();
    let placed = Placed {
        first_cluster: 9,
        clusters: 3,
    };
    let set = entry_set(&units, &upcase, false, placed, 10_000);
    assert_eq!(set.len(), 3 * ENTRY);
    assert_eq!((set[0], set[1], set[32], set[64]), (0x85, 2, 0xC0, 0xC1));
    assert_eq!(set[33], ALLOCATION_POSSIBLE | NO_FAT_CHAIN);
    let mut sum: u16 = 0;
    for (i, byte) in set.iter().enumerate() {
        if i == 2 || i == 3 {
            continue;
        }
        sum = (if sum & 1 == 1 { 0x8000 } else { 0 }) + (sum >> 1) + u16::from(*byte);
    }
    assert_eq!(u16::from_le_bytes([set[2], set[3]]), sum);
    assert_eq!(u16::from_le_bytes([set[36], set[37]]), 0x0205);
}

#[test]
fn copy_and_read_back_detect_a_changed_byte() {
    let content: Vec<u8> = (0..100_000u32).map(|i| i as u8).collect();
    let files = [
        NewFile::new("isos/debian/debian.iso", content.len() as u64),
        NewFile::new("empty.txt", 0),
    ];
    let v = volume();
    let plan = layout(&v, 512, &files, &[vec!["boot".to_owned()]]).unwrap();
    let mut dev = MemoryDevice::new(80 << 20, 512).unwrap();
    plan.write_structures(&mut dev).unwrap();
    let sha = plan
        .write_file(&mut dev, 0, &mut content.as_slice(), &mut |_| true)
        .unwrap();
    plan.write_file(&mut dev, 1, &mut [].as_slice(), &mut |_| true)
        .unwrap();
    plan.finish(&mut dev, &v).unwrap();
    plan.verify_structures(&dev, &v).unwrap();
    plan.verify_file(&dev, 0, &sha, &mut |_| true).unwrap();
    let at = plan.cluster_offset(plan.files[0].first_cluster) as usize + 50_000;
    let mut bytes = dev.as_bytes().to_vec();
    bytes[at] ^= 1;
    let bad = MemoryDevice::from_bytes(bytes, 512).unwrap();
    assert!(matches!(
        plan.verify_file(&bad, 0, &sha, &mut |_| true),
        Err(FormatError::Mismatch(_))
    ));
}

#[test]
fn volume_too_small_for_the_files_is_refused() {
    let v = volume();
    assert!(matches!(
        layout(&v, 512, &[NewFile::new("big.iso", 1 << 30)], &[]),
        Err(FormatError::TooSmall(_))
    ));
}

#[test]
fn file_over_4_gib_is_accepted() {
    let v = Volume {
        sectors: (8u64 << 30) / 512,
        ..volume()
    };
    let plan = layout(&v, 512, &[NewFile::new("windows.iso", 5 << 30)], &[]).unwrap();
    assert_eq!(plan.data_bytes(), 5 << 30);
}
