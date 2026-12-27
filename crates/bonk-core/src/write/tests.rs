// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::Cursor;

use super::*;
use crate::block::MemoryDevice;

fn data(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 253) as u8).collect()
}

fn sha(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn silent() -> impl FnMut(&Progress) -> Control {
    |_| Control::Continue
}

#[test]
fn write_then_verify_an_image_multiple_of_the_sector() -> Result<(), Box<dyn std::error::Error>> {
    let image = data(8 * 512);
    let mut dev = MemoryDevice::new(16 * 512, 512)?;
    let report = write_image(
        &mut Cursor::new(image.clone()),
        &mut dev,
        Some(image.len() as u64),
        1024,
        &mut silent(),
    )?;
    assert_eq!((report.bytes, report.padded_bytes), (4096, 4096));
    assert_eq!(report.sha256, sha(&image));
    assert_eq!(&dev.as_bytes()[..4096], image.as_slice());
    assert!(dev.as_bytes()[4096..].iter().all(|&b| b == 0));
    let verified = verify(&mut dev, report.bytes, &report.sha256, 1024, &mut silent())?;
    assert_eq!(verified.sha256, report.sha256);
    Ok(())
}

#[test]
fn last_part_is_zero_padded_without_changing_the_hash() -> Result<(), Box<dyn std::error::Error>> {
    let image = data(1000); // not a multiple of 512
    let mut dev = MemoryDevice::new(8 * 512, 512)?;
    let report = write_image(
        &mut Cursor::new(image.clone()),
        &mut dev,
        None,
        4096,
        &mut silent(),
    )?;
    assert_eq!((report.bytes, report.padded_bytes), (1000, 1024));
    assert_eq!(report.sha256, sha(&image));
    assert_eq!(&dev.as_bytes()[..1000], image.as_slice());
    assert!(dev.as_bytes()[1000..1024].iter().all(|&b| b == 0));
    verify(&mut dev, 1000, &report.sha256, 4096, &mut silent())?;
    Ok(())
}

#[test]
fn sectors_of_4096_bytes_and_blocks_smaller_than_the_sector()
-> Result<(), Box<dyn std::error::Error>> {
    let image = data(10_000);
    let mut dev = MemoryDevice::new(8 * 4096, 4096)?;
    let report = write_image(
        &mut Cursor::new(image.clone()),
        &mut dev,
        None,
        100,
        &mut silent(),
    )?;
    assert_eq!((report.bytes, report.padded_bytes), (10_000, 12_288));
    verify(&mut dev, report.bytes, &report.sha256, 100, &mut silent())?;
    Ok(())
}

#[test]
fn known_image_too_large_refused_without_writing() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::new(4 * 512, 512)?;
    let image = data(5000);
    let error = write_image(
        &mut Cursor::new(image),
        &mut dev,
        Some(5000),
        512,
        &mut silent(),
    )
    .err();
    assert!(matches!(
        error,
        Some(WriteError::TooLarge {
            device_size: 2048,
            needed: Some(5000)
        })
    ));
    assert!(dev.as_bytes().iter().all(|&b| b == 0));
    Ok(())
}

#[test]
fn unknown_size_image_that_overflows_stops_at_the_media_end()
-> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::new(4 * 512, 512)?;
    let image = data(5000);
    let error = write_image(
        &mut Cursor::new(image.clone()),
        &mut dev,
        None,
        512,
        &mut silent(),
    )
    .err();
    assert!(matches!(
        error,
        Some(WriteError::TooLarge { needed: None, .. })
    ));
    assert_eq!(dev.as_bytes(), &image[..2048]);
    Ok(())
}

#[test]
fn cancel_between_two_blocks() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::new(16 * 512, 512)?;
    let mut calls = 0;
    let mut cancel_after_two = |_: &Progress| {
        calls += 1;
        if calls > 2 {
            Control::Cancel
        } else {
            Control::Continue
        }
    };
    let error = write_image(
        &mut Cursor::new(data(8 * 512)),
        &mut dev,
        None,
        512,
        &mut cancel_after_two,
    )
    .err();
    assert!(matches!(
        error,
        Some(WriteError::Cancelled {
            bytes_written: 1024
        })
    ));
    Ok(())
}

#[test]
fn increasing_progress_with_phases() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::new(16 * 512, 512)?;
    let mut seen = Vec::new();
    let mut record = |p: &Progress| {
        seen.push((p.phase, p.bytes_done));
        Control::Continue
    };
    write_image(
        &mut Cursor::new(data(4 * 512)),
        &mut dev,
        Some(2048),
        512,
        &mut record,
    )?;
    assert_eq!(seen.first(), Some(&(Phase::Write, 0)));
    assert_eq!(seen.last(), Some(&(Phase::Flush, 2048)));
    let writes: Vec<u64> = seen
        .iter()
        .filter(|(p, _)| *p == Phase::Write)
        .map(|(_, b)| *b)
        .collect();
    assert!(writes.windows(2).all(|w| w[0] <= w[1]), "{writes:?}");
    assert_eq!(writes.last(), Some(&2048));
    Ok(())
}

#[test]
fn verify_detects_a_different_byte() -> Result<(), Box<dyn std::error::Error>> {
    let image = data(8 * 512);
    let mut dev = MemoryDevice::new(16 * 512, 512)?;
    let report = write_image(&mut Cursor::new(image), &mut dev, None, 1024, &mut silent())?;
    let mut tampered = dev.as_bytes().to_vec();
    tampered[3000] ^= 0x01;
    let mut bad = MemoryDevice::from_bytes(tampered, 512)?;
    let error = verify(&mut bad, report.bytes, &report.sha256, 1024, &mut silent()).err();
    assert!(
        matches!(error, Some(VerifyError::Mismatch { ref expected, ref actual }) if *expected == report.sha256 && actual != expected)
    );
    assert!(
        verify(
            &mut dev,
            report.bytes - 512,
            &report.sha256,
            1024,
            &mut silent()
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn a_decoded_image_is_measured_as_its_source() -> Result<(), Box<dyn std::error::Error>> {
    let image = data(3000);
    let mut phases = Vec::new();
    let (len, digest) = hash_decoded(&mut Cursor::new(image.clone()), None, 700, &mut |p| {
        phases.push(p.phase);
        Control::Continue
    })?;
    assert_eq!((len, digest), (3000, sha(&image)));
    assert!(!phases.is_empty() && phases.iter().all(|phase| *phase == Phase::Source));
    Ok(())
}

#[test]
fn hash_source_and_compare_without_writing() -> Result<(), Box<dyn std::error::Error>> {
    let image = data(3000);
    let (len, digest) = hash_source_ignoring(
        &mut Cursor::new(image.clone()),
        Some(3000),
        700,
        &[],
        &mut silent(),
    )?;
    assert_eq!((len, digest.as_str()), (3000, sha(&image).as_str()));
    let mut dev = MemoryDevice::new(8 * 512, 512)?;
    write_image(&mut Cursor::new(image), &mut dev, None, 512, &mut silent())?;
    verify(&mut dev, len, &digest, 512, &mut silent())?;
    Ok(())
}

#[test]
fn source_read_error() -> Result<(), Box<dyn std::error::Error>> {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "corrupted stream",
            ))
        }
    }
    let mut dev = MemoryDevice::new(4 * 512, 512)?;
    let error = write_image(&mut Broken, &mut dev, None, 512, &mut silent()).err();
    assert!(matches!(error, Some(WriteError::Source(_))));
    Ok(())
}

#[test]
fn read_back_says_whether_the_cache_was_flushed() -> Result<(), Box<dyn std::error::Error>> {
    struct Sticky(MemoryDevice);
    impl BlockDevice for Sticky {
        fn size(&self) -> u64 {
            self.0.size()
        }
        fn block_size(&self) -> u32 {
            self.0.block_size()
        }
        fn read_at(&self, o: u64, b: &mut [u8]) -> Result<(), BlockError> {
            self.0.read_at(o, b)
        }
        fn write_at(&mut self, o: u64, d: &[u8]) -> Result<(), BlockError> {
            self.0.write_at(o, d)
        }
        fn flush(&mut self) -> Result<(), BlockError> {
            Ok(())
        }
        fn drop_cache(&mut self) -> Result<(), BlockError> {
            Err(BlockError::Io(io::Error::other("refused")))
        }
    }
    let image = data(2048);
    let mut dev = MemoryDevice::new(4096, 512)?;
    let report = write_image(
        &mut Cursor::new(image.clone()),
        &mut dev,
        None,
        512,
        &mut silent(),
    )?;
    assert!(verify(&mut dev, report.bytes, &report.sha256, 512, &mut silent())?.cache_dropped);
    let mut sticky = Sticky(dev);
    let verified = verify(
        &mut sticky,
        report.bytes,
        &report.sha256,
        512,
        &mut silent(),
    )?;
    assert!(!verified.cache_dropped);
    Ok(())
}

#[test]
fn write_to_a_read_only_device_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
    struct ReadOnly(MemoryDevice);
    impl BlockDevice for ReadOnly {
        fn size(&self) -> u64 {
            self.0.size()
        }
        fn block_size(&self) -> u32 {
            self.0.block_size()
        }
        fn read_at(&self, o: u64, b: &mut [u8]) -> Result<(), BlockError> {
            self.0.read_at(o, b)
        }
        fn write_at(&mut self, _: u64, _: &[u8]) -> Result<(), BlockError> {
            Err(BlockError::ReadOnly)
        }
        fn flush(&mut self) -> Result<(), BlockError> {
            Ok(())
        }
    }
    let mut dev = ReadOnly(MemoryDevice::new(4 * 512, 512)?);
    let error = write_image(
        &mut Cursor::new(data(512)),
        &mut dev,
        None,
        512,
        &mut silent(),
    )
    .err();
    assert!(matches!(
        error,
        Some(WriteError::Device(BlockError::ReadOnly))
    ));
    Ok(())
}

#[test]
fn ignored_ranges_are_excluded_on_both_sides_and_the_rest_compared()
-> Result<(), Box<dyn std::error::Error>> {
    let image: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
    let ignore = [10..20u64, 4090..4096];
    let (len, sha) = hash_source_ignoring(
        &mut Cursor::new(image.clone()),
        None,
        1024,
        &ignore,
        &mut |_| Control::Continue,
    )?;
    assert_eq!(len, 4096);
    let mut other = image.clone();
    other[12] ^= 0xFF;
    other[4092] ^= 0xFF;
    let mut dev = MemoryDevice::from_bytes(other.clone(), 512)?;
    assert!(
        verify_ignoring(&mut dev, len, &sha, 1024, &ignore, &mut |_| {
            Control::Continue
        })
        .is_ok()
    );
    assert!(verify(&mut dev, len, &sha, 1024, &mut |_| Control::Continue).is_err());
    other[100] ^= 1;
    let mut dev = MemoryDevice::from_bytes(other, 512)?;
    assert!(matches!(
        verify_ignoring(&mut dev, len, &sha, 1024, &ignore, &mut |_| {
            Control::Continue
        }),
        Err(VerifyError::Mismatch { .. })
    ));
    Ok(())
}

#[test]
fn first_wrong_byte_is_found_outside_ignored_ranges() -> Result<(), Box<dyn std::error::Error>> {
    let image = data(4096);
    let ignore = [10..20u64, 4090..4096];
    let cases: [(&[usize], Option<u64>); 4] = [
        (&[], None),
        (&[12], None),
        (&[12, 3000, 3500], Some(3000)),
        (&[1023, 1024], Some(1023)),
    ];
    for (faults, expected) in cases {
        let mut corrupted = image.clone();
        for &i in faults {
            corrupted[i] ^= 0xFF;
        }
        let mut dev = MemoryDevice::from_bytes(corrupted, 512)?;
        let found = first_difference(
            &mut Cursor::new(image.clone()),
            &mut dev,
            4096,
            1024,
            &ignore,
            &mut silent(),
        )?;
        assert_eq!(found, expected, "{faults:?}");
    }
    Ok(())
}

#[test]
fn image_shorter_than_the_compared_length_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
    let mut dev = MemoryDevice::from_bytes(data(4096), 512)?;
    let error = first_difference(
        &mut Cursor::new(data(1000)),
        &mut dev,
        4096,
        1024,
        &[],
        &mut silent(),
    );
    assert!(matches!(error, Err(VerifyError::Source(_))));
    Ok(())
}

#[test]
fn write_flushes_before_the_cache_holds_more_than_the_interval()
-> Result<(), Box<dyn std::error::Error>> {
    struct Counting {
        dev: MemoryDevice,
        unflushed: u64,
        most_unflushed: u64,
    }
    impl BlockDevice for Counting {
        fn size(&self) -> u64 {
            self.dev.size()
        }
        fn block_size(&self) -> u32 {
            self.dev.block_size()
        }
        fn read_at(&self, o: u64, b: &mut [u8]) -> Result<(), BlockError> {
            self.dev.read_at(o, b)
        }
        fn write_at(&mut self, o: u64, d: &[u8]) -> Result<(), BlockError> {
            self.unflushed += d.len() as u64;
            self.most_unflushed = self.most_unflushed.max(self.unflushed);
            self.dev.write_at(o, d)
        }
        fn flush(&mut self) -> Result<(), BlockError> {
            self.unflushed = 0;
            self.dev.flush()
        }
    }
    let chunk = 1024 * 1024;
    let image = data(3 * FLUSH_EVERY as usize);
    let mut dev = Counting {
        dev: MemoryDevice::new(image.len() as u64, 512)?,
        unflushed: 0,
        most_unflushed: 0,
    };
    write_image(
        &mut Cursor::new(image),
        &mut dev,
        None,
        chunk,
        &mut silent(),
    )?;
    assert!(
        dev.most_unflushed <= FLUSH_EVERY,
        "{} bytes waited for a flush",
        dev.most_unflushed
    );
    assert_eq!(dev.unflushed, 0);
    Ok(())
}

#[test]
fn sha256_text_is_64_hex_digits_in_either_case() {
    let digest = sha(b"bonk");
    assert!(is_sha256(&digest));
    assert!(is_sha256(&digest.to_ascii_uppercase()));
    assert!(!is_sha256(&digest[1..]));
    assert!(!is_sha256(&format!("{}g", &digest[1..])));
    assert!(!is_sha256(""));
}

#[test]
fn save_copies_the_whole_device_and_hashes_it() -> Result<(), Box<dyn std::error::Error>> {
    let content = data(5 * 512);
    let mut dev = MemoryDevice::new(5 * 512, 512)?;
    dev.write_at(0, &content)?;
    let mut saved = Vec::new();
    let mut seen = Vec::new();
    let mut record = |p: &Progress| {
        seen.push((p.phase, p.bytes_done));
        Control::Continue
    };
    let report = save_device(&mut dev, &mut saved, 1024, &mut record)?;
    assert_eq!(saved, content);
    assert_eq!((report.bytes, report.sha256), (2560, sha(&content)));
    assert_eq!(seen.last(), Some(&(Phase::Read, 2560)));
    Ok(())
}

#[test]
fn save_stops_when_asked_or_when_the_output_fails() -> Result<(), Box<dyn std::error::Error>> {
    struct Full;
    impl std::io::Write for Full {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::StorageFull.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut dev = MemoryDevice::new(4 * 512, 512)?;
    let cancelled = save_device(&mut dev, &mut Vec::new(), 512, &mut |_| Control::Cancel);
    assert!(matches!(cancelled, Err(SaveError::Cancelled)));
    let full = save_device(&mut dev, &mut Full, 512, &mut silent());
    assert!(matches!(full, Err(SaveError::Output(_))));
    Ok(())
}
