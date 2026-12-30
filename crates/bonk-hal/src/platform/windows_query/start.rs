// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

use super::ioctl::wide;
use crate::platform::windows_query::from_wide;

pub(super) fn system_partition() -> Option<String> {
    let (key, value) = (wide(r"SYSTEM\Setup"), wide("SystemPartition"));
    let mut text = [0u16; 512];
    let mut bytes = u32::try_from(size_of_val(&text)).unwrap_or(0);
    // SAFETY: both names end with a NUL; `text` holds the `bytes` bytes announced for it.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &raw mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        log::debug!(target: "bonk_hal::windows", status = status; "SystemPartition not read: internal disks with an EFI partition are left out");
        return None;
    }
    Some(from_wide(&text)).filter(|name| !name.is_empty())
}
