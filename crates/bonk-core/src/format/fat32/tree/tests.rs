// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use crate::block::MemoryDevice;
use crate::fat::short_checksum;
use crate::format::fat32::tree::*;

fn volume() -> Volume<'static> {
    Volume {
        first_lba: 2048,
        sectors: (64 << 20) / 512,
        label: Some("KEY"),
        volume_id: 7,
        bios_boot: false,
    }
}

#[test]
fn valid_short_name_stays_as_is_others_get_a_unique_name() {
    let mut taken = ShortNames::default();
    assert!(!short_name("BOOT.WIM", &mut taken).unwrap().1);
    let (a, long) = short_name("bootmgr-x.efi", &mut taken).unwrap();
    assert!(long);
    assert_eq!(&a, b"BOOTMG~1EFI");
    let (b, _) = short_name("bootmgr-y.efi", &mut taken).unwrap();
    assert_eq!(&b, b"BOOTMG~2EFI");
}

#[test]
fn numbered_short_names_shorten_as_the_number_grows() {
    let mut taken = ShortNames::default();
    let names: Vec<[u8; 11]> = (0..100)
        .map(|index| {
            short_name(&format!("bootmgr-{index}.efi"), &mut taken)
                .unwrap()
                .0
        })
        .collect();
    assert_eq!(&names[8], b"BOOTMG~9EFI");
    assert_eq!(&names[9], b"BOOTM~10EFI");
    assert_eq!(&names[98], b"BOOTM~99EFI");
    assert_eq!(&names[99], b"BOOT~100EFI");
    assert_eq!(
        &short_name("a b.efi", &mut taken).unwrap().0,
        b"AB~1    EFI"
    );
    assert_eq!(
        &short_name("bootm+x.efi", &mut taken).unwrap().0,
        b"BOOTMX~1EFI"
    );
}

#[test]
fn thousands_of_alike_names_each_get_their_own() {
    let mut taken = ShortNames::default();
    let names: BTreeSet<[u8; 11]> = (0..200_000)
        .map(|index| {
            short_name(&format!("same {index:07}.txt"), &mut taken)
                .unwrap()
                .0
        })
        .collect();
    assert_eq!(names.len(), 200_000);
}

#[test]
fn directory_longer_than_fat32_allows_is_refused() {
    let files = |count: usize| -> Vec<NewFile> {
        (0..count)
            .map(|index| NewFile::new(&format!("DIR/{index}"), 0))
            .collect()
    };
    let v = volume();
    assert!(layout(&v, 512, &files(MAX_DIRECTORY_ENTRIES - 2), &[]).is_ok());
    assert!(matches!(
        layout(&v, 512, &files(MAX_DIRECTORY_ENTRIES - 1), &[]),
        Err(FormatError::TooLarge(what)) if what.starts_with("/DIR: ")
    ));
}

#[test]
fn lowercase_short_name_keeps_its_uppercase_name() {
    let mut taken = ShortNames::default();
    let (short, long) = short_name("bootmgr", &mut taken).unwrap();
    assert_eq!(&short, b"BOOTMGR    ");
    assert!(long);
    assert_eq!(
        &short_name("setup.exe", &mut taken).unwrap().0,
        b"SETUP   EXE"
    );
    let (again, _) = short_name("BootMgr", &mut taken).unwrap();
    assert_eq!(&again, b"BOOTMG~1   ");
}

#[test]
fn long_entries_follow_the_format() {
    let short = *b"BOOTMG~1EFI";
    let entries = long_entries("bootmgr_long_name.efi", &short).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0][0], 0x42);
    assert_eq!(entries[1][0], 0x01);
    assert!(entries.iter().all(|e| e[11] == ATTR_LONG_NAME));
    assert_eq!(entries[1][1], b'b');
    assert_eq!(entries[0][13], short_checksum(&short));
    assert!(long_entries("a:b", &short).is_err());
}

#[test]
fn refusals_come_before_any_write() {
    let tiny = |f: &[NewFile]| layout(&volume(), 512, f, &[]);
    assert!(matches!(
        tiny(&[NewFile::new("a", 1 << 32)]),
        Err(FormatError::TooLarge(_))
    ));
    assert!(matches!(
        tiny(&[NewFile::new("a", 1 << 31)]),
        Err(FormatError::TooSmall(_))
    ));
    assert!(matches!(
        tiny(&[NewFile::new("A.txt", 1), NewFile::new("a.TXT", 1)]),
        Err(FormatError::Name(_))
    ));
}

#[test]
fn copy_and_read_back_detect_a_changed_byte() {
    let content: Vec<u8> = (0..100_000u32).map(|i| i as u8).collect();
    let files = [
        NewFile::new("sources/install.swm", content.len() as u64),
        NewFile::new("empty.txt", 0),
    ];
    let v = volume();
    let plan = layout(&v, 512, &files, &[vec!["boot".to_owned()]]).unwrap();
    let mut dev = MemoryDevice::new(80 << 20, 512).unwrap();
    plan.write_structures(&mut dev).unwrap();
    let mut copied = 0;
    let sha = plan
        .write_file(&mut dev, 0, &mut content.as_slice(), &mut |n| {
            copied += n;
            true
        })
        .unwrap();
    assert_eq!(copied, content.len() as u64);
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
fn file_shorter_than_announced_is_an_error() {
    let v = volume();
    let plan = layout(&v, 512, &[NewFile::new("a", 1000)], &[]).unwrap();
    let mut dev = MemoryDevice::new(80 << 20, 512).unwrap();
    plan.write_structures(&mut dev).unwrap();
    assert!(matches!(
        plan.write_file(&mut dev, 0, &mut [0u8; 10].as_slice(), &mut |_| true),
        Err(FormatError::Source(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof
    ));
}
