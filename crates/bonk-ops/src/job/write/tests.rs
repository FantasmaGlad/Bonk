// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::BlockDevice;
use bonk_core::partition::inspect;
use bonk_core::repair::needs_repair;

use crate::errors::Code;
use bonk_core::format::table::{TableKind, write_table};
use bonk_core::format::{Filesystem, Ids};
use bonk_core::{BlockError, MemoryDevice};

use super::*;

fn image_on_a_larger_device() -> Result<MemoryDevice, Box<dyn std::error::Error>> {
    let mut image = MemoryDevice::new(8 << 20, 512)?;
    write_table(
        &mut image,
        TableKind::Gpt,
        Filesystem::Fat32,
        None,
        &Ids::from_seed(b"gpt"),
        false,
    )?;
    let mut device = MemoryDevice::new(16 << 20, 512)?;
    device.write_at(0, image.as_bytes())?;
    Ok(device)
}

struct LosesTheEnd {
    inner: MemoryDevice,
    limit: u64,
}

impl BlockDevice for LosesTheEnd {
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
        if offset >= self.limit {
            return Ok(());
        }
        self.inner.write_at(offset, data)
    }
    fn flush(&mut self) -> Result<(), BlockError> {
        Ok(())
    }
}

#[test]
fn repaired_gpt_is_read_back() -> Result<(), Box<dyn std::error::Error>> {
    let mut device = image_on_a_larger_device()?;
    assert!(needs_repair(&inspect(&device)?));
    assert!(
        repair_if_needed(&mut device)
            .map_err(|e| e.message)?
            .is_some()
    );
    assert!(!needs_repair(&inspect(&device)?));
    Ok(())
}

#[test]
fn image_without_gpt_leaves_the_previous_backup_alone() -> Result<(), Box<dyn std::error::Error>> {
    let mut device = MemoryDevice::new(16 << 20, 512)?;
    write_table(
        &mut device,
        TableKind::Gpt,
        Filesystem::Fat32,
        None,
        &Ids::from_seed(b"previous"),
        false,
    )?;
    let mut image = MemoryDevice::new(8 << 20, 512)?;
    write_table(
        &mut image,
        TableKind::Mbr,
        Filesystem::Fat32,
        None,
        &Ids::from_seed(b"mbr"),
        false,
    )?;
    device.write_at(0, image.as_bytes())?;
    let written = device.as_bytes().to_vec();
    assert!(
        repair_if_needed(&mut device)
            .map_err(|e| e.message)?
            .is_none()
    );
    assert!(device.as_bytes() == written.as_slice());
    Ok(())
}

#[test]
fn repair_the_media_does_not_keep_is_a_failure() -> Result<(), Box<dyn std::error::Error>> {
    let mut device = LosesTheEnd {
        inner: image_on_a_larger_device()?,
        limit: 8 << 20,
    };
    let error = repair_if_needed(&mut device)
        .err()
        .ok_or("repair accepted")?;
    assert_eq!(error.code, Code::GptRepairFailed);
    Ok(())
}

struct StickyCache {
    inner: MemoryDevice,
    stale: Option<MemoryDevice>,
}

impl BlockDevice for StickyCache {
    fn size(&self) -> u64 {
        self.inner.size()
    }
    fn block_size(&self) -> u32 {
        self.inner.block_size()
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        self.stale
            .as_ref()
            .unwrap_or(&self.inner)
            .read_at(offset, buf)
    }
    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
        self.inner.write_at(offset, data)
    }
    fn flush(&mut self) -> Result<(), BlockError> {
        Ok(())
    }
    fn drop_cache(&mut self) -> Result<(), BlockError> {
        self.stale = None;
        Ok(())
    }
}

#[test]
fn cache_is_dropped_before_reading_back_the_repaired_gpt() -> Result<(), Box<dyn std::error::Error>>
{
    let inner = image_on_a_larger_device()?;
    let mut copy = MemoryDevice::new(inner.size(), inner.block_size())?;
    copy.write_at(0, inner.as_bytes())?;
    let stale = Some(copy);
    let mut device = StickyCache { inner, stale };
    assert!(
        repair_if_needed(&mut device)
            .map_err(|e| e.message)?
            .is_some()
    );
    assert!(device.stale.is_none());
    Ok(())
}
