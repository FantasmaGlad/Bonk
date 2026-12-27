// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileTypeExt;
use std::path::Path;
use std::process::Command;

use bonk_core::{BlockDevice, BlockError, check_geometry};

use super::Elevation;
use crate::disk::Disk;
use crate::image::Access;
use crate::target::{OpenTargetError, mount_points};

const DIOCGSECTORSIZE: libc::c_ulong = 0x4004_6480;
const DIOCGMEDIASIZE: libc::c_ulong = 0x4008_6481;
const DIOCGFLUSH: libc::c_ulong = 0x2000_6487;

fn denied(path: &Path, elevation: Elevation) -> BlockError {
    if elevation == Elevation::Never {
        return super::denied_without_elevation(path.display());
    }
    BlockError::Io(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "{}: insufficient rights; run Bonk as root, through doas or sudo",
            path.display()
        ),
    ))
}

pub(super) fn prepare(path: &Path, access: Access, elevation: Elevation) -> Result<(), BlockError> {
    if crate::image::has_access(path, access) {
        Ok(())
    } else {
        Err(denied(path, elevation))
    }
}

pub(super) struct FreebsdDisk {
    file: File,
    size: u64,
    block_size: u32,
    read_only: bool,
}

fn geometry(file: &File) -> Result<(u64, u32), BlockError> {
    let (mut block_size, mut size): (libc::c_uint, libc::off_t) = (0, 0);
    // SAFETY: valid descriptor; each request writes into a variable of the type `sys/disk.h` declares.
    let read = unsafe {
        libc::ioctl(file.as_raw_fd(), DIOCGSECTORSIZE, &raw mut block_size) == 0
            && libc::ioctl(file.as_raw_fd(), DIOCGMEDIASIZE, &raw mut size) == 0
    };
    if !read {
        return Err(BlockError::Io(io::Error::last_os_error()));
    }
    let size = u64::try_from(size).map_err(|_| BlockError::InvalidGeometry {
        size: 0,
        block_size,
    })?;
    check_geometry(size, block_size)?;
    Ok((size, block_size))
}

pub(super) fn open(
    path: &Path,
    access: Access,
    elevation: Elevation,
) -> Result<FreebsdDisk, BlockError> {
    let read_only = access == Access::ReadOnly;
    let file = OpenOptions::new()
        .read(true)
        .write(!read_only)
        .open(path)
        .map_err(|error| match error.kind() {
            io::ErrorKind::PermissionDenied => denied(path, elevation),
            _ => BlockError::Io(error),
        })?;
    if !file.metadata()?.file_type().is_char_device() {
        return Err(BlockError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{}: not a disk device", path.display()),
        )));
    }
    let (size, block_size) = geometry(&file)?;
    log::debug!(
        target: "bonk_hal::freebsd",
        path = path.display().to_string().as_str(), size_bytes = size,
        block_size = block_size, read_only = read_only;
        "disk opened"
    );
    Ok(FreebsdDisk {
        file,
        size,
        block_size,
        read_only,
    })
}

impl BlockDevice for FreebsdDisk {
    fn size(&self) -> u64 {
        self.size
    }

    fn block_size(&self) -> u32 {
        self.block_size
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        crate::image::read_checked(&self.file, (self.size, self.block_size), offset, buf)
    }

    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
        let geometry = (self.size, self.block_size);
        crate::image::write_checked(&self.file, geometry, self.read_only, offset, data)
    }

    fn flush(&mut self) -> Result<(), BlockError> {
        if self.read_only {
            return Ok(());
        }
        // SAFETY: valid descriptor; the request takes no argument.
        if unsafe { libc::ioctl(self.file.as_raw_fd(), DIOCGFLUSH) } != 0 {
            return Err(BlockError::Io(io::Error::last_os_error()));
        }
        Ok(())
    }
}

pub(super) fn unmount(disk: &Disk) -> Result<Vec<String>, OpenTargetError> {
    super::unmount_with(&mount_points(disk), &|mount| {
        Command::new("/sbin/umount").arg(mount).output()
    })
}
