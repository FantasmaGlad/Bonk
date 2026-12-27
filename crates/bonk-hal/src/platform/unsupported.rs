// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use bonk_core::BlockError;
use bonk_core::format::Filesystem;

use super::{Capability, Elevation, Missing, OpenedDisk, Platform, format_capability};
use crate::disk::Disk;
use crate::enumerate::{EnumerateError, SourceRead};
use crate::image::Access;
use crate::target::OpenTargetError;

#[derive(Debug, Clone, Copy, Default)]
pub struct Unsupported;

fn no_raw_access() -> BlockError {
    BlockError::Io(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "raw disk access is not available on this system",
    ))
}

fn unsupported() -> EnumerateError {
    if cfg!(target_os = "android") {
        return EnumerateError::ThroughTermuxUsb;
    }
    EnumerateError::Unsupported {
        os: std::env::consts::OS,
    }
}

impl Platform for Unsupported {
    fn enumerate(&self) -> Result<Vec<Disk>, EnumerateError> {
        Err(unsupported())
    }

    fn enumerate_recorded(&self) -> (Result<Vec<Disk>, EnumerateError>, Vec<SourceRead>) {
        (Err(unsupported()), Vec::new())
    }

    fn enumerate_from_capture(&self, _reads: &[SourceRead]) -> Result<Vec<Disk>, EnumerateError> {
        Err(unsupported())
    }

    fn unmount(&self, _disk: &Disk, _elevation: Elevation) -> Result<Vec<String>, OpenTargetError> {
        Err(OpenTargetError::Unmount(format!(
            "unmounting is not available on {}",
            std::env::consts::OS
        )))
    }

    fn capabilities(&self) -> Vec<Capability> {
        let no = |name: &str| {
            Capability::no(
                name,
                Missing::OsUnsupported,
                format!("disk access is not available on {}", std::env::consts::OS),
            )
        };
        let mut all = vec![no("write"), no("elevate"), no("eject"), no("cancel")];
        all.extend(Filesystem::ALL.map(|fs| no(&format_capability(fs))));
        all
    }

    fn format_partition(
        &self,
        _partition: &Path,
        _fs: Filesystem,
        _label: Option<&str>,
        _elevation: Elevation,
    ) -> Result<(), BlockError> {
        Err(no_raw_access())
    }

    fn rescan(&self, _disk: &Path, _elevation: Elevation) -> Result<(), BlockError> {
        Err(no_raw_access())
    }

    fn prepare_access(
        &self,
        _path: &Path,
        _access: Access,
        _elevation: Elevation,
        _cancelled: &dyn Fn() -> bool,
    ) -> Result<(), BlockError> {
        Err(no_raw_access())
    }

    fn open_disk(
        &self,
        _path: &Path,
        _access: Access,
        _elevation: Elevation,
        _cancelled: &dyn Fn() -> bool,
    ) -> Result<OpenedDisk, BlockError> {
        Err(no_raw_access())
    }

    fn is_privileged(&self) -> bool {
        false
    }

    fn kernel_release(&self) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_operation_fails_without_pretending() {
        let platform = Unsupported;
        assert!(matches!(
            platform.enumerate(),
            Err(EnumerateError::Unsupported { .. })
        ));
        let (result, reads) = platform.enumerate_recorded();
        assert!(result.is_err());
        assert!(reads.is_empty());
        assert!(platform.enumerate_from_capture(&[]).is_err());
        assert!(matches!(
            platform.open_disk(Path::new("disk"), Access::ReadOnly, Elevation::Auto, &|| false),
            Err(BlockError::Io(err)) if err.kind() == std::io::ErrorKind::Unsupported
        ));
        assert_eq!(platform.kernel_release(), None);
    }
}
