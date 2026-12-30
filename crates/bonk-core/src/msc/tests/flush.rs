// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::super::cache::WriteCache;
use super::*;

const HEADER: [u8; 4] = [0, 0, 0, 0];

fn mode_reply(parts: &[&[u8]]) -> Vec<u8> {
    let mut reply = parts.concat();
    reply[0] = u8::try_from(reply.len() - 1).unwrap_or(u8::MAX);
    reply
}

fn refusing(key: u8, code: u8) -> Fake {
    let mut fake = Fake::new(16);
    fake.fault = (0x35, Fault::Check);
    fake.sense_key = key;
    fake.sense_code = code;
    fake
}

fn flushes(fake: &Fake) -> usize {
    fake.commands.iter().filter(|c| **c == 0x35).count()
}

#[test]
fn drive_without_a_cache_may_refuse_to_flush_it() -> Result<(), BlockError> {
    let disabled = mode_reply(&[&HEADER, &[0x08, 2, 0, 0]]);
    let unreported = Fake::new(16).mode_reply;
    for code in [ASC_INVALID_OPCODE, ASC_INVALID_FIELD] {
        for reply in [&disabled, &unreported, &vec![0; 3]] {
            let mut fake = refusing(SENSE_ILLEGAL_REQUEST, code);
            fake.mode_reply.clone_from(reply);
            let mut disk = UsbDisk::open(&mut fake)?;
            disk.flush()?;
            disk.write_at(0, &[7; BLOCK])?;
            disk.flush()?;
            assert_eq!(flushes(&fake), 1);
        }
    }
    Ok(())
}

#[test]
fn drive_that_refuses_to_describe_its_cache_has_none() -> Result<(), BlockError> {
    let mut fake = refusing(SENSE_ILLEGAL_REQUEST, ASC_INVALID_FIELD);
    fake.mode_refusal = Some((SENSE_ILLEGAL_REQUEST, ASC_INVALID_OPCODE));
    UsbDisk::open(&mut fake)?.flush()?;
    Ok(())
}

#[test]
fn enabled_cache_that_cannot_be_flushed_is_an_error() -> Result<(), BlockError> {
    let mut fake = refusing(SENSE_ILLEGAL_REQUEST, ASC_INVALID_FIELD);
    fake.mode_reply = mode_reply(&[&HEADER, &[0x08, 2, 0x04, 0]]);
    let mut disk = UsbDisk::open(&mut fake)?;
    let error = disk.flush().err().map(|e| e.to_string());
    assert!(
        error.as_deref().is_some_and(|e| e.contains("05/24")),
        "{error:?}"
    );
    disk.flush()?;
    assert_eq!(flushes(&fake), 2);
    Ok(())
}

#[test]
fn reply_shorter_than_it_announces_is_an_error() -> Result<(), BlockError> {
    let whole = mode_reply(&[&HEADER, &[0x01, 2, 0, 0], &[0x08, 2, 0x04, 0]]);
    for length in 1..whole.len() {
        let mut fake = refusing(SENSE_ILLEGAL_REQUEST, ASC_INVALID_FIELD);
        fake.mode_reply = whole[..length].to_vec();
        let error = UsbDisk::open(&mut fake)?.flush().err();
        assert!(
            error
                .as_ref()
                .is_some_and(|e| e.to_string().contains("short USB transfer")),
            "{length} bytes: {error:?}"
        );
    }
    let mut longer = refusing(SENSE_ILLEGAL_REQUEST, ASC_INVALID_FIELD);
    longer.mode_reply = vec![0; 192];
    longer.mode_reply[0] = 0xFF;
    UsbDisk::open(&mut longer)?.flush()?;
    Ok(())
}

#[test]
fn a_caching_page_past_the_end_of_a_long_reply_is_asked_for_alone() -> Result<(), BlockError> {
    let first = [&HEADER[..], &[0x01, 200, 0x04], &[0; 185]].concat();
    let split = [&HEADER[..], &[0x01, 184], &[0; 184], &[0x08, 18]].concat();
    for mut truncated in [first, split] {
        assert_eq!(truncated.len(), 192);
        truncated[0] = 230;
        let with_page = |flags| {
            let mut fake = refusing(SENSE_ILLEGAL_REQUEST, ASC_INVALID_FIELD);
            fake.mode_reply.clone_from(&truncated);
            fake.caching_page = Some(mode_reply(&[&HEADER, &[0x08, 2, flags, 0]]));
            fake
        };
        assert!(UsbDisk::open(&mut with_page(0x04))?.flush().is_err());
        assert!(UsbDisk::open(&mut with_page(0))?.flush().is_ok());
        let mut without_page = with_page(0);
        without_page.caching_page = None;
        assert!(UsbDisk::open(&mut without_page)?.flush().is_ok());
        let mut broken = with_page(0);
        broken.caching_page = Some(vec![7, 0, 0]);
        assert!(UsbDisk::open(&mut broken)?.flush().is_err());
    }
    Ok(())
}

#[test]
fn failure_while_asking_for_the_cache_is_an_error() -> Result<(), BlockError> {
    for (key, code) in [(3, 0x0C), (4, 0x44), (SENSE_ILLEGAL_REQUEST, 0x25)] {
        let mut fake = refusing(SENSE_ILLEGAL_REQUEST, ASC_INVALID_FIELD);
        fake.mode_refusal = Some((key, code));
        assert!(UsbDisk::open(&mut fake)?.flush().is_err(), "key {key:#x}");
    }
    Ok(())
}

#[test]
fn any_other_flush_failure_stays_an_error() -> Result<(), BlockError> {
    for key in (0..16).filter(|key| *key != SENSE_ILLEGAL_REQUEST) {
        let mut fake = refusing(key, ASC_INVALID_FIELD);
        assert!(UsbDisk::open(&mut fake)?.flush().is_err(), "key {key:#x}");
    }
    for code in [0x21, 0x25, 0x26, 0x27, 0x2C] {
        let mut fake = refusing(SENSE_ILLEGAL_REQUEST, code);
        assert!(UsbDisk::open(&mut fake)?.flush().is_err(), "code {code:#x}");
    }
    let mut lost = refusing(SENSE_ILLEGAL_REQUEST, ASC_INVALID_FIELD);
    lost.sense_lost = true;
    assert!(UsbDisk::open(&mut lost)?.flush().is_err());
    for fault in [Fault::Phase, Fault::BadTag, Fault::BadSignature] {
        let mut fake = Fake::new(16);
        fake.fault = (0x35, fault);
        assert!(UsbDisk::open(&mut fake)?.flush().is_err());
    }
    Ok(())
}

#[test]
fn caching_page_is_found_among_the_others() {
    let descriptor = [0, 3, 0xE3, 0x11, 0, 0, 8, 0];
    let with_descriptor = [0, 0, 0, 8];
    let before = [0x01, 3, 0x04, 0x04, 0x04];
    let subpage = [0x5A, 0x01, 0, 2, 0x08, 2];
    let enabled = [0x88, 2, 0x04, 0];
    let pages = [
        &with_descriptor[..],
        &descriptor,
        &before,
        &subpage,
        &enabled,
    ];
    assert_eq!(
        WriteCache::from_mode_reply(&mode_reply(&pages)),
        WriteCache::Enabled
    );
    let found = |bytes: &[u8]| WriteCache::from_mode_reply(bytes);
    assert_eq!(found(&[3, 0, 0, 0, 0x08, 1, 0x01]), WriteCache::Disabled);
    for reply in [
        &[][..],
        &[3, 0, 0],
        &[3, 0, 0, 0],
        &[3, 0, 0, 200, 0x08, 2, 0x04],
        &[5, 0, 0, 0, 0x08, 2],
        &[7, 0, 0, 0, 0x48, 1, 0, 0],
        &[7, 0, 0, 0, 0x01, 200, 0x08, 2, 0x04],
        &[0; 192],
    ] {
        assert_eq!(found(reply), WriteCache::Unreported, "{reply:?}");
    }
}
