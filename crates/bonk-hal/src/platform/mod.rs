// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#[cfg(target_os = "freebsd")]
mod freebsd;
#[cfg(target_os = "freebsd")]
mod freebsd_disk;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_disk;
#[cfg(any(target_os = "linux", target_os = "android"))]
mod termux;
#[cfg(any(target_os = "linux", target_os = "android"))]
pub use termux::{HandedOver, handed_over, usb_id};
#[cfg(target_os = "linux")]
mod udisks;
mod unsupported;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod windows_disk;
#[cfg(windows)]
mod windows_helper;
#[cfg(windows)]
mod windows_query;

use std::path::Path;

use bonk_core::format::Filesystem;
use bonk_core::{BlockDevice, BlockError};
use schemars::JsonSchema;
use serde::Serialize;

pub use unsupported::Unsupported;

#[cfg(any(target_os = "linux", target_os = "android"))]
fn proc_kernel_release() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .ok()
        .map(|text| text.trim().to_owned())
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "freebsd"))]
fn is_root() -> bool {
    // SAFETY: `geteuid` has no argument and cannot fail.
    unsafe { libc::geteuid() == 0 }
}

#[cfg(any(
    target_os = "linux",
    target_os = "macos",
    target_os = "freebsd",
    windows
))]
fn denied_without_elevation(path: impl std::fmt::Display) -> BlockError {
    BlockError::Io(std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        format!("{path}: insufficient rights, elevation disabled"),
    ))
}

use crate::disk::Disk;
use crate::enumerate::{EnumerateError, SourceRead};
use crate::image::Access;
use crate::target::OpenTargetError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Elevation {
    #[default]
    Auto,
    Never,
}

/// Why a function is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Missing {
    /// A host tool is missing: `detail` names it.
    MissingTool,
    /// This system does not allow it, or Bonk does not know how yet.
    OsUnsupported,
    /// The system refuses this user.
    NoPermission,
}

/// A function the host allows, or why it does not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Capability {
    /// Stable name: `write`, `format.fat32`...
    pub name: String,
    pub available: bool,
    pub missing: Option<Missing>,
    pub detail: Option<String>,
}

impl Capability {
    #[must_use]
    pub fn yes(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            available: true,
            missing: None,
            detail: None,
        }
    }

    #[must_use]
    pub fn no(name: &str, missing: Missing, detail: impl Into<String>) -> Self {
        Self {
            name: name.to_owned(),
            available: false,
            missing: Some(missing),
            detail: Some(detail.into()),
        }
    }
}

#[must_use]
pub fn format_capability(fs: Filesystem) -> String {
    format!("format.{}", fs.name())
}

pub struct OpenedDisk {
    pub device: Box<dyn BlockDevice>,
    pub disk: Disk,
    pub others: Vec<Disk>,
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn unmount_with(
    mounts: &[String],
    run: &dyn Fn(&str) -> std::io::Result<std::process::Output>,
) -> Result<Vec<String>, OpenTargetError> {
    let mut done = Vec::new();
    for mount in mounts {
        log::debug!(target: "bonk_hal::target", mount = mount.as_str(); "unmounting");
        match run(mount) {
            Ok(output) if output.status.success() => done.push(mount.clone()),
            Ok(output) => {
                return Err(OpenTargetError::Unmount(format!(
                    "could not unmount {mount}: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )));
            }
            Err(err) => {
                return Err(OpenTargetError::Unmount(format!(
                    "could not unmount {mount}: {err}"
                )));
            }
        }
    }
    Ok(done)
}

#[cfg(any(
    target_os = "linux",
    target_os = "macos",
    target_os = "freebsd",
    windows
))]
fn described_while_held(
    device: Box<dyn BlockDevice>,
    path: &Path,
    disks: Result<Vec<Disk>, EnumerateError>,
) -> Result<OpenedDisk, BlockError> {
    let gone = || {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{}: the disk disappeared once opened", path.display()),
        )
    };
    #[cfg(unix)]
    let listed = &path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    #[cfg(not(unix))]
    let listed = path;
    let mut others =
        disks.map_err(|error| BlockError::Io(std::io::Error::other(error.to_string())))?;
    let at = others
        .iter()
        .position(|disk| Path::new(&disk.path) == listed)
        .ok_or_else(gone)?;
    let disk = others.remove(at);
    Ok(OpenedDisk {
        device,
        disk,
        others,
    })
}

pub trait Platform: Send + Sync {
    fn enumerate(&self) -> Result<Vec<Disk>, EnumerateError>;

    fn enumerate_recorded(&self) -> (Result<Vec<Disk>, EnumerateError>, Vec<SourceRead>);

    fn enumerate_from_capture(&self, reads: &[SourceRead]) -> Result<Vec<Disk>, EnumerateError>;

    fn unmount(&self, disk: &Disk, elevation: Elevation) -> Result<Vec<String>, OpenTargetError>;

    fn prepare_access(
        &self,
        path: &Path,
        access: Access,
        elevation: Elevation,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), BlockError>;

    fn open_disk(
        &self,
        path: &Path,
        access: Access,
        elevation: Elevation,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<OpenedDisk, BlockError>;

    fn capabilities(&self) -> Vec<Capability>;

    fn format_partition(
        &self,
        partition: &Path,
        fs: Filesystem,
        label: Option<&str>,
        elevation: Elevation,
    ) -> Result<(), BlockError>;

    fn rescan(&self, disk: &Path, elevation: Elevation) -> Result<(), BlockError>;

    fn is_privileged(&self) -> bool;

    fn kernel_release(&self) -> Option<String>;

    fn awake_advice(&self) -> Option<&'static str> {
        None
    }
}

#[must_use]
pub fn is_device_path(path: &str) -> bool {
    path.starts_with("/dev/") || path.starts_with(r"\\.\")
}

pub fn run_elevated_helper(client: u32, pipe: &str, disk: u32) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_helper::serve(client, pipe, disk)
    }
    #[cfg(not(windows))]
    {
        let _ = (client, pipe, disk);
        Err("the elevated helper only exists on Windows".to_owned())
    }
}

#[cfg(any(
    windows,
    target_os = "macos",
    target_os = "linux",
    target_os = "android",
    target_os = "freebsd"
))]
fn writing_capabilities(
    elevate: Capability,
    hosted_format: impl Fn(Filesystem, &str) -> Capability,
) -> Vec<Capability> {
    let mut all = vec![
        Capability::yes("write"),
        elevate,
        Capability::no("eject", Missing::OsUnsupported, "not in Bonk yet"),
        Capability::yes("cancel"),
    ];
    all.extend(Filesystem::ALL.map(|fs| {
        let name = format_capability(fs);
        if fs.is_native() {
            Capability::yes(&name)
        } else {
            hosted_format(fs, &name)
        }
    }));
    all
}

#[cfg(any(windows, target_os = "macos", target_os = "freebsd"))]
fn native_capabilities(elevate: Capability) -> Vec<Capability> {
    writing_capabilities(elevate, |_, name| {
        Capability::no(
            name,
            Missing::OsUnsupported,
            "not in Bonk yet on this system",
        )
    })
}

#[must_use]
pub fn current() -> &'static dyn Platform {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if let Some(termux) = termux::from_env() {
        return termux;
    }
    #[cfg(target_os = "linux")]
    {
        &linux::Linux
    }
    #[cfg(windows)]
    {
        &windows::Windows
    }
    #[cfg(target_os = "macos")]
    {
        &macos::Macos
    }
    #[cfg(target_os = "freebsd")]
    {
        &freebsd::Freebsd
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "freebsd",
        windows
    )))]
    {
        &Unsupported
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "freebsd",
        windows
    ))]
    #[test]
    fn an_opened_disk_comes_with_the_other_connected_disks() -> Result<(), BlockError> {
        let disk = |path: &str| Disk {
            id: path.to_owned(),
            path: path.to_owned(),
            model: "Key".to_owned(),
            serial: None,
            size_bytes: 512,
            bus: crate::disk::Bus::Usb,
            kind: crate::disk::DiskKind::Physical,
            removable_flag: true,
            logical_block_size: None,
            location: None,
            fs_type: None,
            holders: Vec::new(),
            partitions: Vec::new(),
        };
        let listed = ["/absent/a", "/absent/b", "/absent/c"].map(disk);
        let device = || bonk_core::MemoryDevice::new(512, 512).map(Box::new);
        let opened = described_while_held(device()?, Path::new("/absent/b"), Ok(listed.to_vec()))?;
        assert_eq!(opened.disk, listed[1]);
        assert_eq!(opened.others, [listed[0].clone(), listed[2].clone()]);
        let gone = described_while_held(device()?, Path::new("/absent/d"), Ok(listed.to_vec()));
        assert!(
            matches!(gone, Err(BlockError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound)
        );
        Ok(())
    }

    #[test]
    fn device_is_recognized_by_its_shape() {
        assert!(is_device_path("/dev/sdb"));
        assert!(is_device_path(r"\\.\PhysicalDrive1"));
        assert!(!is_device_path("image.img"));
        assert!(!is_device_path(r"C:\image.img"));
    }
}
