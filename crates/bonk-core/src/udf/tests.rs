// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use super::*;

fn names(tree: &Tree) -> Vec<String> {
    tree.files.iter().map(|f| f.path.join("/")).collect()
}

#[test]
fn tree_reads_with_its_three_content_forms() {
    let image = testing::image();
    let udf = Udf::open(image.as_slice()).unwrap();
    let tree = udf.tree().unwrap();
    assert_eq!(names(&tree), ["SOURCES/boot.wim", "readme.txt"]);
    assert_eq!(
        tree.directories,
        [vec!["SOURCES".to_owned()], vec!["empty".to_owned()]]
    );

    let inline = tree.find(&["README.TXT"]).unwrap();
    assert_eq!(inline.size, 5);
    let mut buf = [0; 5];
    read_content(image.as_slice(), &inline.content, 0, &mut buf).unwrap();
    assert_eq!(&buf, b"hello");

    let parts = tree.find(&["sources", "boot.wim"]).unwrap();
    assert_eq!(parts.size, 3000);
    let mut buf = vec![0; 3000];
    read_content(image.as_slice(), &parts.content, 0, &mut buf).unwrap();
    assert!(buf[..2048].iter().all(|b| *b == 0xAA));
    assert!(buf[2048..].iter().all(|b| *b == 0xBB));
    let mut buf = [0; 4];
    read_content(image.as_slice(), &parts.content, 2046, &mut buf).unwrap();
    assert_eq!(buf, [0xAA, 0xAA, 0xBB, 0xBB]);
}

#[test]
fn directory_listed_twice_is_refused() {
    let mut image = testing::image();
    let icb = (300 + 2) * 2048 + 140 + 24;
    assert_eq!(image[icb..icb + 4], 6u32.to_le_bytes());
    image[icb..icb + 4].copy_from_slice(&3u32.to_le_bytes());
    let udf = Udf::open(image.as_slice()).unwrap();
    assert!(matches!(
        udf.tree(),
        Err(UdfError::Malformed("directory listed twice"))
    ));
}

#[test]
fn names_repeated_by_a_deep_tree_are_bounded() {
    let image = testing::deep(31, 4000);
    let tree = Udf::open(image.as_slice()).unwrap().tree().unwrap();
    assert_eq!((tree.files.len(), tree.directories.len()), (4000, 31));
    let image = testing::deep(31, 8000);
    assert!(matches!(
        Udf::open(image.as_slice()).unwrap().tree(),
        Err(UdfError::Malformed("file list too large"))
    ));
}

#[test]
fn attributes_longer_than_memory_are_refused() {
    let image = testing::image_with_attributes(u32::MAX);
    assert!(matches!(
        Udf::open(image.as_slice()).unwrap().tree(),
        Err(UdfError::Malformed("extents outside the entry"))
    ));
}

#[test]
fn without_an_anchor_it_is_not_udf() {
    let image = vec![0u8; 1 << 20];
    assert!(matches!(Udf::open(image.as_slice()), Err(UdfError::NotUdf)));
    assert!(matches!(Udf::open([].as_slice()), Err(UdfError::NotUdf)));
}

#[test]
fn name_cannot_leave_the_tree() {
    for raw in [
        &b"\x08.."[..],
        b"\x08a/b",
        b"\x08a\\b",
        b"\x08",
        b"",
        b"\x07abc",
        b"\x10abc",
    ] {
        assert!(decode_name(raw).is_err(), "{raw:?}");
    }
    assert_eq!(decode_name(b"\x08caf\xE9").unwrap(), "café");
    assert_eq!(decode_name(b"\x10\x00a\x00b").unwrap(), "ab");
}

#[test]
fn damaged_image_never_panics() {
    let good = testing::image();
    let ranges = [
        256 * 2048..256 * 2048 + 32,
        258 * 2048 + 200..258 * 2048 + 460,
        300 * 2048..309 * 2048 + 240,
    ];
    for range in ranges {
        for at in range.step_by(3) {
            let mut bad = good.clone();
            bad[at] ^= 0xFF;
            if let Ok(udf) = Udf::open(bad.as_slice()) {
                let _ = udf.tree();
            }
        }
    }
}
