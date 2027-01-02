// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::block::MemoryDevice;
use crate::format::exfat::edit::*;
use crate::format::exfat::testing::{edit_root, place};
use crate::format::exfat::{self, Volume as NewVolume};
use crate::read_at::read_range;

const MIB: u64 = 1 << 20;
const VOLUME: NewVolume<'static> = NewVolume {
    first_lba: 2048,
    sectors: 64 * MIB / 512,
    label: Some("BonkVault"),
    volume_id: 7,
};
const SPAN: Span = Span {
    first_lba: VOLUME.first_lba,
    sectors: VOLUME.sectors,
};

fn empty() -> Result<MemoryDevice, FormatError> {
    let mut dev = MemoryDevice::new(66 * MIB, 512).map_err(FormatError::from)?;
    exfat::write(&mut dev, &VOLUME)?;
    Ok(dev)
}

fn add(dev: &mut MemoryDevice, name: &str, data: &[u8]) -> Result<Added, FormatError> {
    let mut reader = data;
    add_file(
        dev,
        SPAN,
        name,
        data.len() as u64,
        false,
        &mut reader,
        &mut |_| true,
    )
}

fn listed(dev: &MemoryDevice) -> Result<Vec<(String, u64)>, FormatError> {
    Ok(Reader::open(dev, VOLUME.first_lba, VOLUME.sectors)?
        .files()?
        .into_iter()
        .map(|file| (file.path, file.size_bytes))
        .collect())
}

fn content(dev: &MemoryDevice, name: &str) -> Result<Vec<u8>, FormatError> {
    let volume = Volume::read(dev, VOLUME.first_lba, VOLUME.sectors)?;
    let raw = Reader::entries(&volume.root_bytes, &mut None)
        .into_iter()
        .find(|raw| raw.name == name)
        .ok_or_else(|| invalid("absent"))?;
    Ok(read_range(
        dev,
        volume.cluster_offset(raw.first_cluster),
        raw.length,
    )?)
}

#[test]
fn added_file_reads_back_contiguous_and_the_volume_stays_clean() -> Result<(), FormatError> {
    let mut dev = empty()?;
    let data: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7) as u8).collect();
    let added = add(&mut dev, "debian-live.iso", &data)?;
    assert_eq!(added.size_bytes, data.len() as u64);
    verify_file(&dev, SPAN, "debian-live.iso", &added.sha256, &mut |_| true)?;
    assert!(
        verify_file(&dev, SPAN, "debian-live.iso", &"0".repeat(64), &mut |_| {
            true
        })
        .is_err()
    );
    add(&mut dev, "empty.txt", &[])?;
    assert_eq!(
        listed(&dev)?,
        [
            ("debian-live.iso".to_owned(), data.len() as u64),
            ("empty.txt".to_owned(), 0)
        ]
    );
    assert_eq!(content(&dev, "debian-live.iso")?, data);
    let at = VOLUME.first_lba * 512 + added.volume_offset;
    assert_eq!(read_range(&dev, at, data.len() as u64)?, data);
    let start = VOLUME.first_lba * 512;
    assert_eq!(
        read_range(&dev, start + VOLUME_FLAGS, 1)?[0] & VOLUME_DIRTY,
        0
    );
    Ok(())
}

#[test]
fn existing_or_refused_name_writes_nothing() -> Result<(), FormatError> {
    let mut dev = empty()?;
    add(&mut dev, "Ubuntu.iso", b"abc")?;
    let before = dev.as_bytes().to_vec();
    assert!(matches!(
        add(&mut dev, "UBUNTU.ISO", b"x"),
        Err(FormatError::Name(_))
    ));
    assert!(matches!(
        add(&mut dev, "a/b.iso", b"x"),
        Err(FormatError::Name(_))
    ));
    assert_eq!(dev.as_bytes(), before.as_slice());
    Ok(())
}

#[test]
fn without_contiguous_room_nothing_is_written() -> Result<(), FormatError> {
    let mut dev = empty()?;
    let before = dev.as_bytes().to_vec();
    let mut reader = std::io::repeat(0);
    let refused = add_file(
        &mut dev,
        SPAN,
        "too_big.iso",
        100 * MIB,
        false,
        &mut reader,
        &mut |_| true,
    );
    assert!(matches!(refused, Err(FormatError::TooLarge(_))));
    assert_eq!(dev.as_bytes(), before.as_slice());
    Ok(())
}

#[test]
fn removed_file_frees_its_room() -> Result<(), FormatError> {
    let mut dev = empty()?;
    let big = vec![1u8; 40 * MIB as usize];
    add(&mut dev, "a.iso", &big)?;
    assert!(matches!(
        add(&mut dev, "b.iso", &big),
        Err(FormatError::TooLarge(_))
    ));
    assert_eq!(remove_file(&mut dev, SPAN, "A.ISO")?, big.len() as u64);
    assert!(listed(&dev)?.is_empty());
    add(&mut dev, "b.iso", &big)?;
    assert_eq!(listed(&dev)?, [("b.iso".to_owned(), big.len() as u64)]);
    assert!(matches!(
        remove_file(&mut dev, SPAN, "absent.iso"),
        Err(FormatError::Name(_))
    ));
    Ok(())
}

#[test]
fn a_copy_that_stops_leaves_the_volume_as_it_was() -> Result<(), FormatError> {
    let mut dev = empty()?;
    add(&mut dev, "kept.iso", b"kept")?;
    let flags = |dev: &MemoryDevice| -> Result<u8, FormatError> {
        Ok(read_range(dev, VOLUME.first_lba * 512 + VOLUME_FLAGS, 1)?[0])
    };
    for dirty in [false, true] {
        set_dirty(&mut dev, VOLUME.first_lba * 512, dirty)?;
        let (names, before) = (listed(&dev)?, flags(&dev)?);
        let bitmap = Volume::read(&dev, VOLUME.first_lba, VOLUME.sectors)?.bitmap;
        for (length, goes_on) in [(9 * MIB, false), (MIB, true)] {
            let mut reader = std::io::Read::take(std::io::repeat(5), length);
            let stopped = add_file(
                &mut dev,
                SPAN,
                "stopped.iso",
                9 * MIB,
                false,
                &mut reader,
                &mut |_| goes_on,
            );
            assert!(matches!(stopped, Err(FormatError::Source(_))));
            assert_eq!((listed(&dev)?, flags(&dev)?), (names.clone(), before));
            let now = Volume::read(&dev, VOLUME.first_lba, VOLUME.sectors)?.bitmap;
            assert!(now == bitmap);
        }
    }
    Ok(())
}

#[test]
fn file_said_to_begin_outside_the_volume_is_refused() -> Result<(), FormatError> {
    let mut dev = empty()?;
    add(&mut dev, "a.iso", b"abc")?;
    let clusters = Volume::read(&dev, SPAN.first_lba, SPAN.sectors)?.clusters;
    let last = FIRST_CLUSTER + clusters - 1;
    for (first, length) in [
        (0, 3),
        (1, 3),
        (last + 1, 3),
        (last, 1 << 20),
        (2, u64::MAX),
    ] {
        edit_root(&mut dev, SPAN.first_lba, SPAN.sectors, |root| {
            place(root, "a.iso", first, length);
        })?;
        let before = dev.as_bytes().to_vec();
        let verified = verify_file(&dev, SPAN, "a.iso", &"0".repeat(64), &mut |_| true);
        assert!(
            matches!(verified, Err(FormatError::Invalid(_))),
            "{first} {length}: {verified:?}"
        );
        if first != 0 {
            let removed = remove_file(&mut dev, SPAN, "a.iso");
            assert!(
                matches!(removed, Err(FormatError::Invalid(_))),
                "{first} {length}: {removed:?}"
            );
        }
        assert!(dev.as_bytes() == before, "{first} {length}");
    }
    Ok(())
}

#[test]
fn file_may_end_at_the_last_cluster() -> Result<(), FormatError> {
    let mut dev = empty()?;
    add(&mut dev, "a.iso", b"abc")?;
    let volume = Volume::read(&dev, SPAN.first_lba, SPAN.sectors)?;
    let last = FIRST_CLUSTER + volume.clusters - 1;
    let cluster = volume.cluster_bytes;
    for (first, length, refused) in [
        (last, cluster + 1, true),
        (last - 1, 2 * cluster + 1, true),
        (last - 1, 2 * cluster, false),
    ] {
        edit_root(&mut dev, SPAN.first_lba, SPAN.sectors, |root| {
            place(root, "a.iso", first, length);
        })?;
        let removed = remove_file(&mut dev, SPAN, "a.iso");
        if refused {
            assert!(
                matches!(removed, Err(FormatError::Invalid(_))),
                "{removed:?}"
            );
        } else {
            assert_eq!(removed?, length);
        }
    }
    Ok(())
}

#[test]
fn looping_bitmap_chain_is_refused() -> Result<(), FormatError> {
    let mut dev = empty()?;
    let volume = Volume::read(&dev, SPAN.first_lba, SPAN.sectors)?;
    let bitmap = bitmap_cluster(&volume.root_bytes)?;
    let free = volume.free_run(1).ok_or_else(|| invalid("full"))?;
    let fat = SPAN.first_lba * 512 + read_u32(&dev, 80)? * 512;
    for links in [vec![(bitmap, bitmap)], vec![(bitmap, free), (free, bitmap)]] {
        let writes: Vec<(u64, Vec<u8>)> = links
            .iter()
            .map(|(from, to)| (fat + u64::from(*from) * 4, to.to_le_bytes().to_vec()))
            .collect();
        patch(&mut dev, &writes)?;
        let before = dev.as_bytes().to_vec();
        for refused in [
            add(&mut dev, "a.iso", b"abc").map(|_| ()),
            Volume::read(&dev, SPAN.first_lba, SPAN.sectors).map(|_| ()),
        ] {
            assert!(
                matches!(refused, Err(FormatError::Invalid(_))),
                "{links:?}: {refused:?}"
            );
        }
        assert!(dev.as_bytes() == before, "{links:?}");
    }
    Ok(())
}

fn read_u32(dev: &MemoryDevice, at: u64) -> Result<u64, FormatError> {
    let bytes = read_range(dev, SPAN.first_lba * 512 + at, 4)?;
    Ok(u64::from(crate::bytes::u32_le(&bytes, 0)))
}
