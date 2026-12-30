// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use bonk_core::{BlockError, MemoryDevice};

use super::*;

fn ids() -> Ids {
    Ids::from_seed(b"test")
}

#[test]
fn fat32_refused_on_4_kib_sectors_leaves_no_table() {
    let mut device = MemoryDevice::new(100 << 20, 4096).unwrap();
    let result = write_volume(
        &mut device,
        TableKind::Gpt,
        Filesystem::Fat32,
        None,
        &ids(),
        &|| false,
    );
    assert!(result.is_err());
    assert!(device.as_bytes().iter().all(|b| *b == 0));
}

#[test]
fn cancel_stops_the_format_between_its_steps() {
    let mut device = MemoryDevice::new(100 << 20, 512).unwrap();
    let result = write_volume(
        &mut device,
        TableKind::Gpt,
        Filesystem::Fat32,
        None,
        &ids(),
        &|| true,
    );
    assert_eq!(result.err().map(|e| e.code), Some(Code::Cancelled));
    let volume = 1 << 20;
    assert!(
        device.as_bytes()[volume..volume + 512]
            .iter()
            .all(|b| *b == 0)
    );
}

struct AltersTheTable {
    inner: MemoryDevice,
    at: u64,
}

impl BlockDevice for AltersTheTable {
    fn size(&self) -> u64 {
        self.inner.size()
    }
    fn block_size(&self) -> u32 {
        self.inner.block_size()
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        self.inner.read_at(offset, buf)
    }
    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
        self.inner.write_at(offset, data)
    }
    fn flush(&mut self) -> Result<(), BlockError> {
        let mut sector = [0u8; 512];
        self.inner.read_at(self.at, &mut sector)?;
        sector[500] ^= 1;
        self.inner.write_at(self.at, &sector)
    }
}

#[test]
fn a_partition_table_the_drive_alters_is_not_a_success() {
    const SIZE: u64 = 100 << 20;
    let last = SIZE - 512;
    for (kind, at) in [
        (TableKind::Mbr, 0),
        (TableKind::Gpt, 0),
        (TableKind::Gpt, 512),
        (TableKind::Gpt, last),
    ] {
        let mut device = AltersTheTable {
            inner: MemoryDevice::new(SIZE, 512).unwrap(),
            at,
        };
        let result = write_volume(&mut device, kind, Filesystem::Fat32, None, &ids(), &|| {
            false
        });
        let code = result.err().map(|error| error.code);
        assert_eq!(code, Some(Code::FormatFailed), "{} at {at}", kind.name());
    }
}
