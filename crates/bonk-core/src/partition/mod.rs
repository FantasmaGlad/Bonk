mod gpt;
mod gpt_header;
mod mbr;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
#[cfg(test)]
mod tests;

use schemars::JsonSchema;
use serde::Serialize;

use crate::block::{BlockDevice, BlockError};
use crate::bytes::{u16_le, u32_le, u64_le};
use crate::read_at::read_range;

use gpt::{HeaderAndEntries, check_gpt, read_header};
pub(crate) use gpt_header::{GptHeaderFields, gpt_header_bytes};
#[cfg(test)]
pub(crate) use mbr::chs;
pub(crate) use mbr::{CHS_PAST_LIMIT, mbr_sector};
use mbr::{check_mbr, parse_mbr};

const GPT_SIGNATURE: &[u8; 8] = b"EFI PART";

/// Minimum GPT header size (UEFI 2.x).
const GPT_HEADER_MIN: usize = 92;

/// Cap on the entry table read: 1 MiB, far above the usual 16 KiB.
const GPT_ENTRIES_LIMIT: u64 = 1 << 20;

pub(crate) const ALIGNMENT_BYTES: u64 = 1 << 20;

pub(crate) const MBR_PROTECTIVE: u8 = 0xEE;
pub(crate) const MBR_ESP: u8 = 0xEF;
pub const ESP_GUID_TEXT: &str = "C12A7328-F81F-11D2-BA4B-00A0C93EC93B";

/// CRC-32 (IEEE 802.3), as GPT uses it.
#[must_use]
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// A finding of the inspection, identified by a stable code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Finding {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MbrEntry {
    pub index: u8,
    pub bootable: bool,
    /// Partition type (`0xEE`: protective MBR of a GPT).
    pub kind: u8,
    pub start_lba: u32,
    pub sectors: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Mbr {
    /// The `55 AA` bytes at the end of the first sector.
    pub signature_valid: bool,
    pub protective: bool,
    pub entries: Vec<MbrEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GptHeader {
    /// Sector where the header was read.
    pub read_at_lba: u64,
    pub revision: u32,
    pub header_size: u32,
    pub header_crc_ok: bool,
    pub my_lba: u64,
    pub alternate_lba: u64,
    pub first_usable_lba: u64,
    pub last_usable_lba: u64,
    pub disk_guid: String,
    pub entries_lba: u64,
    pub entry_count: u32,
    pub entry_size: u32,
    pub entries_crc_ok: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GptEntry {
    pub index: u32,
    pub type_guid: String,
    pub unique_guid: String,
    pub first_lba: u64,
    pub last_lba: u64,
    pub attributes: u64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Gpt {
    pub primary: Option<GptHeader>,
    pub backup: Option<GptHeader>,
    /// Entries of the primary table if readable, otherwise of the backup table.
    pub entries: Vec<GptEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Layout {
    pub size_bytes: u64,
    /// Logical sector size retained (512 or 4096), from the position of the GPT header.
    pub logical_block_size: u32,
    pub mbr: Option<Mbr>,
    pub gpt: Option<Gpt>,
    pub findings: Vec<Finding>,
}

/// The GPT header is at sector 1, so 512 or 4096 bytes in.
fn logical_block_size(dev: &dyn BlockDevice, size: u64) -> u32 {
    [512u32, 4096]
        .into_iter()
        .find(|bs| {
            u64::from(*bs) + 8 <= size
                && read_range(dev, u64::from(*bs), 8).is_ok_and(|b| b.as_slice() == GPT_SIGNATURE)
        })
        .unwrap_or(512)
}

/// A damaged primary header may name any sector: the last one is tried when the named one holds no valid
/// header.
fn read_backup(
    dev: &dyn BlockDevice,
    block: u64,
    named: u64,
    last_lba: u64,
) -> Result<Option<HeaderAndEntries>, BlockError> {
    let at = |lba: u64| {
        if lba > 1 {
            read_header(dev, lba, block)
        } else {
            Ok(None)
        }
    };
    let found = at(named)?;
    if named == last_lba || found.as_ref().is_some_and(|(h, _)| h.header_crc_ok) {
        return Ok(found);
    }
    let fallback = at(last_lba)?.filter(|(h, _)| h.header_crc_ok);
    Ok(fallback.or(found))
}

/// Entries come from the first copy whose table checksum holds, else from any readable copy.
fn read_gpt(dev: &dyn BlockDevice, block: u64, last_lba: u64) -> Result<Option<Gpt>, BlockError> {
    let primary = read_header(dev, 1, block)?;
    let named = primary
        .as_ref()
        .map_or(last_lba, |(h, _)| h.alternate_lba)
        .min(last_lba);
    let backup = read_backup(dev, block, named, last_lba)?;
    if primary.is_none() && backup.is_none() {
        return Ok(None);
    }
    let entries = primary
        .as_ref()
        .filter(|(h, _)| h.entries_crc_ok)
        .or(backup.as_ref().filter(|(h, _)| h.entries_crc_ok))
        .or(primary.as_ref())
        .or(backup.as_ref())
        .map(|(_, entries)| entries.clone())
        .unwrap_or_default();
    Ok(Some(Gpt {
        primary: primary.map(|(h, _)| h),
        backup: backup.map(|(h, _)| h),
        entries,
    }))
}

/// Unreadable or inconsistent content becomes a finding, not an error.
pub fn inspect(dev: &dyn BlockDevice) -> Result<Layout, BlockError> {
    let size = dev.size();
    if size < 1024 {
        return Ok(too_small(dev, size));
    }
    let mut findings = Vec::new();
    let mut note = |severity, code, message: String| {
        findings.push(Finding {
            severity,
            code,
            message,
        });
    };
    let logical = logical_block_size(dev, size);
    let block = u64::from(logical);
    let mbr = parse_mbr(&read_range(dev, 0, 512)?);
    let last_lba = (size / block).saturating_sub(1);
    let gpt = read_gpt(dev, block, last_lba)?;

    check_presence(mbr.as_ref(), gpt.is_some(), &mut note);
    if let Some(m) = &mbr {
        check_mbr(m, block, size, gpt.is_some(), &mut note);
    }
    if let Some(g) = &gpt {
        check_gpt(g, block, last_lba, &mut note);
    }
    check_size(size, logical, &mut note);

    Ok(Layout {
        size_bytes: size,
        logical_block_size: logical,
        mbr,
        gpt,
        findings,
    })
}

fn too_small(dev: &dyn BlockDevice, size: u64) -> Layout {
    Layout {
        size_bytes: size,
        logical_block_size: dev.block_size(),
        mbr: None,
        gpt: None,
        findings: vec![Finding {
            severity: Severity::Error,
            code: "too_small",
            message: format!("{size} bytes: too small to hold a partition table"),
        }],
    }
}

fn check_presence(
    mbr: Option<&Mbr>,
    has_gpt: bool,
    note: &mut impl FnMut(Severity, &'static str, String),
) {
    let message = match (mbr, has_gpt) {
        (None, false) => "neither MBR nor GPT: blank disk or a filesystem on the whole disk",
        (Some(m), false) if !m.signature_valid => "MBR signature missing and no GPT",
        _ => return,
    };
    note(Severity::Info, "no_partition_table", message.to_owned());
}

fn check_size(size: u64, logical: u32, note: &mut impl FnMut(Severity, &'static str, String)) {
    if !size.is_multiple_of(u64::from(logical)) {
        note(
            Severity::Warning,
            "size_not_multiple_of_block",
            format!("{size} bytes are not a multiple of the {logical} byte sector"),
        );
    }
}

/// Usual text form; the first three fields are little-endian.
fn guid(b: &[u8]) -> String {
    format!(
        "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        u32_le(b, 0),
        u16_le(b, 4),
        u16_le(b, 6),
        b[8],
        b[9],
        b[10],
        b[11],
        b[12],
        b[13],
        b[14],
        b[15]
    )
}
