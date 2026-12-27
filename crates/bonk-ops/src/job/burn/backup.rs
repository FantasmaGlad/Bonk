// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::cell::RefCell;
use std::io;
use std::path::PathBuf;

use bonk_core::write::{Control, Progress, SaveReport};
use bonk_core::{BlockDevice, BlockError, check_access};
use bonk_hal::Access;
use bonk_optical::{BLOCK, Burner};
use schemars::JsonSchema;
use serde::Serialize;

use super::disc::{READ_BLOCKS, refused};
use super::report::DriveInfo;
use super::verify::recorded_bytes;
use super::{Optical, find};
use crate::errors::Code;
use crate::job::backup::{copy, create, read_back, remove_partial};
use crate::job::translate::guarded;
use crate::job::types::{Deps, JobError, SCHEMA_VERSION};

#[derive(Debug, Clone)]
pub struct DiscBackupJob {
    pub drive: String,
    pub destination: PathBuf,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DiscBackupDone {
    pub schema_version: u32,
    pub event: &'static str,
    pub drive: DriveInfo,
    pub destination: String,
    pub read: SaveReport,
}

pub fn backup_disc(
    job: &DiscBackupJob,
    optical: &Optical,
    deps: &Deps<'_>,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<DiscBackupDone, JobError> {
    let drive = find(&job.drive, optical)?;
    let mut burner =
        (optical.open)(&drive, Access::ReadOnly).map_err(|e| refused(e, Code::DiscRefused))?;
    let bytes = recorded_bytes(&mut burner)?;
    let file = create(&job.destination)?;
    let mut device = DiscDevice {
        burner: RefCell::new(&mut burner),
        size: bytes,
    };
    let mut report = guarded(deps, progress);
    let saved = copy(&mut device, file, &mut report)
        .and_then(|read| read_back(&job.destination, &read, &mut report).map(|()| read));
    match saved {
        Ok(read) => Ok(DiscBackupDone {
            schema_version: SCHEMA_VERSION,
            event: "result",
            drive: DriveInfo::from(&drive),
            destination: job.destination.display().to_string(),
            read,
        }),
        Err(error) => {
            remove_partial(&job.destination);
            Err(error)
        }
    }
}

struct DiscDevice<'a> {
    burner: RefCell<&'a mut Burner>,
    size: u64,
}

impl BlockDevice for DiscDevice<'_> {
    fn size(&self) -> u64 {
        self.size
    }

    fn block_size(&self) -> u32 {
        BLOCK as u32
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        check_access(self.size, self.block_size(), offset, buf.len())?;
        let out_of_range = BlockError::OutOfRange {
            offset,
            len: buf.len() as u64,
            size: self.size,
        };
        let mut lba = u32::try_from(offset / BLOCK as u64).map_err(|_| out_of_range)?;
        let mut burner = self.burner.borrow_mut();
        for part in buf.chunks_mut(READ_BLOCKS as usize * BLOCK) {
            burner
                .read(lba, part)
                .map_err(|error| BlockError::Io(io::Error::other(error)))?;
            lba = lba.saturating_add(READ_BLOCKS);
        }
        Ok(())
    }

    fn write_at(&mut self, _offset: u64, _data: &[u8]) -> Result<(), BlockError> {
        Err(BlockError::ReadOnly)
    }

    fn flush(&mut self) -> Result<(), BlockError> {
        Ok(())
    }
}
