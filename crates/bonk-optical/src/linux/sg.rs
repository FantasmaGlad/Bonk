// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

use bonk_hal::Access;

use crate::error::OpticalError;
use crate::scsi::{Data, Scsi, ScsiError, Sense};

const SG_IO: libc::c_ulong = 0x2285;
const SG_INTERFACE_ID: libc::c_int = b'S' as libc::c_int;
const SG_DXFER_NONE: libc::c_int = -1;
const SG_DXFER_TO_DEV: libc::c_int = -2;
const SG_DXFER_FROM_DEV: libc::c_int = -3;
const SG_INFO_CHECK: libc::c_uint = 0x1;
const SENSE_LEN: usize = 64;

#[repr(C)]
struct SgIoHdr {
    interface_id: libc::c_int,
    dxfer_direction: libc::c_int,
    cmd_len: libc::c_uchar,
    mx_sb_len: libc::c_uchar,
    iovec_count: libc::c_ushort,
    dxfer_len: libc::c_uint,
    dxferp: *mut libc::c_void,
    cmdp: *const libc::c_uchar,
    sbp: *mut libc::c_uchar,
    timeout: libc::c_uint,
    flags: libc::c_uint,
    pack_id: libc::c_int,
    usr_ptr: *mut libc::c_void,
    status: libc::c_uchar,
    masked_status: libc::c_uchar,
    msg_status: libc::c_uchar,
    sb_len_wr: libc::c_uchar,
    host_status: libc::c_ushort,
    driver_status: libc::c_ushort,
    resid: libc::c_int,
    duration: libc::c_uint,
    info: libc::c_uint,
}

pub(crate) struct SgDrive {
    file: File,
}

impl SgDrive {
    pub(crate) fn open(path: &str, access: Access) -> Result<Self, OpticalError> {
        let exclusive = access == Access::ReadWrite;
        let flags = if exclusive { libc::O_EXCL } else { 0 };
        OpenOptions::new()
            .read(true)
            .write(exclusive)
            .custom_flags(libc::O_NONBLOCK | flags)
            .open(path)
            .map(|file| Self { file })
            .map_err(|source| match source.raw_os_error() {
                Some(libc::EBUSY) => OpticalError::Busy(path.to_owned()),
                _ => OpticalError::Open {
                    path: path.to_owned(),
                    source,
                },
            })
    }
}

impl SgIoHdr {
    fn new(
        cdb: &[u8],
        data: Data<'_>,
        sense: &mut [u8; SENSE_LEN],
        timeout: Duration,
    ) -> Result<Self, ScsiError> {
        let (direction, pointer, length) = match data {
            Data::None => (SG_DXFER_NONE, std::ptr::null_mut(), 0),
            Data::In(buf) => (SG_DXFER_FROM_DEV, buf.as_mut_ptr(), buf.len()),
            Data::Out(buf) => (SG_DXFER_TO_DEV, buf.as_ptr().cast_mut(), buf.len()),
        };
        Ok(Self {
            interface_id: SG_INTERFACE_ID,
            dxfer_direction: direction,
            cmd_len: u8::try_from(cdb.len()).map_err(|_| invalid("command too long"))?,
            mx_sb_len: SENSE_LEN as libc::c_uchar,
            iovec_count: 0,
            dxfer_len: u32::try_from(length).map_err(|_| invalid("transfer too long"))?,
            dxferp: pointer.cast(),
            cmdp: cdb.as_ptr(),
            sbp: sense.as_mut_ptr(),
            timeout: u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX),
            flags: 0,
            pack_id: 0,
            usr_ptr: std::ptr::null_mut(),
            status: 0,
            masked_status: 0,
            msg_status: 0,
            sb_len_wr: 0,
            host_status: 0,
            driver_status: 0,
            resid: 0,
            duration: 0,
            info: 0,
        })
    }

    fn outcome(&self, sense: &[u8]) -> Result<usize, ScsiError> {
        if self.info & SG_INFO_CHECK == 0 {
            let resid = u32::try_from(self.resid).unwrap_or(0);
            return Ok(self.dxfer_len.saturating_sub(resid) as usize);
        }
        if self.status != 0 || self.sb_len_wr > 0 {
            let written = usize::from(self.sb_len_wr).min(SENSE_LEN);
            return Err(ScsiError::Check(Sense::parse(&sense[..written])));
        }
        Err(ScsiError::Io(io::Error::other(format!(
            "host status {:#x}, driver status {:#x}",
            self.host_status, self.driver_status
        ))))
    }
}

impl Scsi for SgDrive {
    fn execute(
        &mut self,
        cdb: &[u8],
        data: Data<'_>,
        timeout: Duration,
    ) -> Result<usize, ScsiError> {
        let mut sense = [0u8; SENSE_LEN];
        let mut header = SgIoHdr::new(cdb, data, &mut sense, timeout)?;
        // SAFETY: `header` is the `sg_io_hdr` SG_IO expects; the command, data and sense buffers it points to live
        // through the call with the lengths it declares, and a data-out buffer is only read by the kernel.
        if unsafe { libc::ioctl(self.file.as_raw_fd(), SG_IO as _, &raw mut header) } < 0 {
            return Err(ScsiError::Io(io::Error::last_os_error()));
        }
        header.outcome(&sense)
    }
}

fn invalid(what: &'static str) -> ScsiError {
    ScsiError::Io(io::Error::new(io::ErrorKind::InvalidInput, what))
}
