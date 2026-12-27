// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::ffi::CString;
use std::io;
use std::path::Path;
use std::time::Instant;

use bonk_core::BlockError;
use bonk_core::format::Filesystem;

use super::{
    Capability, Elevation, Missing, OpenedDisk, Platform, Unsupported, described_while_held,
    freebsd_disk, native_capabilities,
};
use crate::disk::Disk;
use crate::enumerate::{EnumerateError, SourceRead};
use crate::freebsd_facts::{
    CONFXML, RawFacts, RawMount, SOURCE, attachments_from_msgbuf, geoms_from_confxml, normalize,
};
use crate::image::Access;
use crate::target::OpenTargetError;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Freebsd;

fn failed(what: &str, source: io::Error) -> EnumerateError {
    EnumerateError::Io {
        what: what.to_owned(),
        source,
    }
}

fn sysctl_text(name: &str) -> io::Result<String> {
    let key = CString::new(name).map_err(io::Error::other)?;
    let mut length: libc::size_t = 0;
    // SAFETY: valid name; a null buffer only asks for the length.
    if unsafe {
        libc::sysctlbyname(
            key.as_ptr(),
            std::ptr::null_mut(),
            &raw mut length,
            std::ptr::null(),
            0,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = vec![0u8; length + length / 2 + 4096];
    let mut filled = buffer.len();
    // SAFETY: the buffer holds `filled` bytes; the kernel writes at most that and updates the count.
    if unsafe {
        libc::sysctlbyname(
            key.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &raw mut filled,
            std::ptr::null(),
            0,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    buffer.truncate(filled);
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}

fn text(field: &[libc::c_char]) -> String {
    let bytes: Vec<u8> = field
        .iter()
        .map(|c| c.to_ne_bytes()[0])
        .take_while(|byte| *byte != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn mounts() -> io::Result<Vec<RawMount>> {
    // SAFETY: a null buffer only asks for the number of mounted file systems.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    let count = usize::try_from(count).map_err(|_| io::Error::last_os_error())?;
    // SAFETY: `statfs` is plain data; all zeroes is a valid value.
    let mut table = vec![unsafe { std::mem::zeroed::<libc::statfs>() }; count + 8];
    let bytes = libc::c_long::try_from(std::mem::size_of_val(table.as_slice()))
        .map_err(io::Error::other)?;
    // SAFETY: the buffer holds `bytes` bytes of `statfs` entries.
    let filled = unsafe { libc::getfsstat(table.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    table.truncate(usize::try_from(filled).map_err(|_| io::Error::last_os_error())?);
    Ok(table
        .iter()
        .map(|entry| RawMount {
            from: text(&entry.f_mntfromname),
            on: text(&entry.f_mntonname),
            fs: text(&entry.f_fstypename),
        })
        .collect())
}

fn collect() -> Result<RawFacts, EnumerateError> {
    let confxml = sysctl_text(CONFXML).map_err(|e| failed(CONFXML, e))?;
    let attachments = match sysctl_text("kern.msgbuf") {
        Ok(text) => attachments_from_msgbuf(&text),
        Err(error) => {
            log::warn!(
                target: "bonk_hal::freebsd", error = error.to_string().as_str();
                "kern.msgbuf unreadable: every bus stays unknown"
            );
            Vec::new()
        }
    };
    Ok(RawFacts {
        geoms: geoms_from_confxml(&confxml)?,
        attachments,
        mounts: mounts().map_err(|e| failed("getfsstat", e))?,
    })
}

impl Platform for Freebsd {
    fn enumerate(&self) -> Result<Vec<Disk>, EnumerateError> {
        normalize(&collect()?)
    }

    fn enumerate_recorded(&self) -> (Result<Vec<Disk>, EnumerateError>, Vec<SourceRead>) {
        let started = Instant::now();
        let facts = collect();
        let micros = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        let mut read = SourceRead {
            path: SOURCE.to_owned(),
            kind: "file".to_owned(),
            ok: facts.is_ok(),
            bytes: None,
            error: None,
            micros,
            content: None,
        };
        match facts {
            Ok(facts) => {
                let content = serde_json::to_string(&facts).unwrap_or_default();
                read.bytes = Some(content.len());
                read.content = Some(content);
                (normalize(&facts), vec![read])
            }
            Err(error) => {
                read.error = Some(error.to_string());
                (Err(error), vec![read])
            }
        }
    }

    fn enumerate_from_capture(&self, _reads: &[SourceRead]) -> Result<Vec<Disk>, EnumerateError> {
        Err(EnumerateError::Malformed {
            what: "capture".to_owned(),
            detail: "no FreeBSD facts in this capture".to_owned(),
        })
    }

    fn unmount(&self, disk: &Disk, _elevation: Elevation) -> Result<Vec<String>, OpenTargetError> {
        freebsd_disk::unmount(disk)
    }

    fn prepare_access(
        &self,
        path: &Path,
        access: Access,
        elevation: Elevation,
        _cancelled: &dyn Fn() -> bool,
    ) -> Result<(), BlockError> {
        freebsd_disk::prepare(path, access, elevation)
    }

    fn open_disk(
        &self,
        path: &Path,
        access: Access,
        elevation: Elevation,
        _cancelled: &dyn Fn() -> bool,
    ) -> Result<OpenedDisk, BlockError> {
        let device = freebsd_disk::open(path, access, elevation)?;
        described_while_held(Box::new(device), path, self.enumerate())
    }

    fn capabilities(&self) -> Vec<Capability> {
        native_capabilities(Capability::no(
            "elevate",
            Missing::OsUnsupported,
            "run Bonk as root, through doas or sudo",
        ))
    }

    fn format_partition(
        &self,
        partition: &Path,
        fs: Filesystem,
        label: Option<&str>,
        elevation: Elevation,
    ) -> Result<(), BlockError> {
        Unsupported.format_partition(partition, fs, label, elevation)
    }

    fn rescan(&self, _disk: &Path, _elevation: Elevation) -> Result<(), BlockError> {
        Ok(())
    }

    fn is_privileged(&self) -> bool {
        super::is_root()
    }

    fn kernel_release(&self) -> Option<String> {
        sysctl_text("kern.osrelease")
            .ok()
            .map(|release| release.trim_end_matches('\0').trim().to_owned())
    }
}
