// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::bytes::put_u64;
use schemars::JsonSchema;
use serde::Serialize;

use super::{ALIGNMENT, Filesystem, FormatError, Ids, zero_range};
use crate::block::BlockDevice;
use crate::partition::{
    CHS_PAST_LIMIT, GptHeaderFields, MBR_PROTECTIVE, crc32, gpt_header_bytes, mbr_sector,
};
use crate::read_at::read_range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TableKind {
    Gpt,
    Mbr,
}

impl TableKind {
    pub const ALL: [Self; 2] = [Self::Gpt, Self::Mbr];
    pub const FORMAT_DEFAULT: Self = Self::Gpt;
    pub const WINDOWS_DEFAULT: Self = Self::Mbr;
    pub const VAULT_DEFAULT: Self = Self::Mbr;

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Gpt => "gpt",
            Self::Mbr => "mbr",
        }
    }
}

/// The partition the drive will carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PartitionPlan {
    pub first_lba: u64,
    pub last_lba: u64,
}

impl PartitionPlan {
    #[must_use]
    pub fn sectors(self) -> u64 {
        self.last_lba - self.first_lba + 1
    }
}

const GPT_ENTRIES: u32 = 128;
const GPT_ENTRY_SIZE: u32 = 128;
const GPT_REVISION: u32 = 0x0001_0000;
const GPT_ENTRIES_LBA: u64 = 2;
const GUID_BASIC_DATA: [u8; 16] = [
    0xA2, 0xA0, 0xD0, 0xEB, 0xE5, 0xB9, 0x33, 0x44, 0x87, 0xC0, 0x68, 0xB6, 0xB7, 0x26, 0x99, 0xC7,
];
pub const GUID_LINUX: [u8; 16] = [
    0xAF, 0x3D, 0xC6, 0x0F, 0x83, 0x84, 0x72, 0x47, 0x8E, 0x79, 0x3D, 0x69, 0xD8, 0x47, 0x7D, 0xE4,
];
pub const GUID_ESP: [u8; 16] = [
    0x28, 0x73, 0x2A, 0xC1, 0x1F, 0xF8, 0xD2, 0x11, 0xBA, 0x4B, 0x00, 0xA0, 0xC9, 0x3E, 0xC9, 0x3B,
];

pub(crate) fn gpt_type(fs: Filesystem) -> [u8; 16] {
    match fs {
        Filesystem::Fat32 | Filesystem::Exfat | Filesystem::Ntfs => GUID_BASIC_DATA,
        Filesystem::Ext4 => GUID_LINUX,
    }
}

pub(crate) fn mbr_type(fs: Filesystem) -> u8 {
    match fs {
        Filesystem::Fat32 => 0x0C,
        Filesystem::Exfat | Filesystem::Ntfs => 0x07,
        Filesystem::Ext4 => 0x83,
    }
}

fn gpt_table_sectors(block: u64) -> u64 {
    (u64::from(GPT_ENTRIES) * u64::from(GPT_ENTRY_SIZE)).div_ceil(block)
}

pub(crate) fn usable_end(
    size: u64,
    block: u32,
    kind: TableKind,
) -> Result<Option<u64>, FormatError> {
    let block = u64::from(block);
    let sectors = size / block;
    Ok(match kind {
        TableKind::Gpt => sectors.checked_sub(gpt_table_sectors(block) + 2),
        TableKind::Mbr => {
            if sectors > u64::from(u32::MAX) {
                return Err(FormatError::TooLarge(format!(
                    "an MBR table cannot address {size} bytes: choose GPT"
                )));
            }
            sectors.checked_sub(1)
        }
    })
}

pub fn plan(size: u64, block: u32, kind: TableKind) -> Result<PartitionPlan, FormatError> {
    let first_lba = ALIGNMENT.div_ceil(u64::from(block));
    match usable_end(size, block, kind)? {
        Some(last_lba) if last_lba > first_lba => Ok(PartitionPlan {
            first_lba,
            last_lba,
        }),
        _ => Err(FormatError::TooSmall(format!(
            "drive of {size} bytes too small for a table and a partition"
        ))),
    }
}

pub(crate) struct Slot<'a> {
    pub(crate) part: PartitionPlan,
    pub(crate) gpt_type: [u8; 16],
    pub(crate) mbr_type: u8,
    pub(crate) guid: [u8; 16],
    pub(crate) name: Option<&'a str>,
}

fn protective_mbr(block: usize, last: u64) -> Vec<u8> {
    let sectors = u32::try_from(last).unwrap_or(u32::MAX);
    let mut sector = mbr_sector(block, 0, &[(MBR_PROTECTIVE, 1, sectors)]);
    if sector[451..454] == CHS_PAST_LIMIT {
        sector[451..454].fill(0xFF);
    }
    sector
}

fn gpt_entries(slots: &[Slot<'_>], len: usize) -> Vec<u8> {
    let mut table = vec![0u8; len];
    for (slot, entry) in slots
        .iter()
        .zip(table.as_chunks_mut::<{ GPT_ENTRY_SIZE as usize }>().0)
    {
        entry[..16].copy_from_slice(&slot.gpt_type);
        entry[16..32].copy_from_slice(&slot.guid);
        put_u64(entry, 32, slot.part.first_lba);
        put_u64(entry, 40, slot.part.last_lba);
        let mut units = Vec::with_capacity(36);
        for character in slot.name.unwrap_or_default().chars() {
            let mut pair = [0u16; 2];
            let encoded = character.encode_utf16(&mut pair);
            if units.len() + encoded.len() > 36 {
                break;
            }
            units.extend_from_slice(encoded);
        }
        for (i, unit) in units.into_iter().enumerate() {
            entry[56 + i * 2..58 + i * 2].copy_from_slice(&unit.to_le_bytes());
        }
    }
    table
}

type Written = Vec<(u64, Vec<u8>)>;

fn gpt_table(dev: &dyn BlockDevice, slots: &[Slot<'_>], ids: &Ids) -> Written {
    let block = u64::from(dev.block_size());
    let block_len = dev.block_size() as usize;
    let last = dev.size() / block - 1;
    let table_sectors = gpt_table_sectors(block);

    let table = gpt_entries(slots, table_sectors as usize * block_len);
    let table_len = (GPT_ENTRIES * GPT_ENTRY_SIZE) as usize;
    let table_crc = crc32(&table[..table_len]);

    let backup_entries = last - table_sectors;
    let header = |my_lba, alternate_lba, entries_lba| GptHeaderFields {
        revision: GPT_REVISION,
        my_lba,
        alternate_lba,
        first_usable: GPT_ENTRIES_LBA + table_sectors,
        last_usable: backup_entries - 1,
        guid: ids.disk_guid,
        entries_lba,
        entry_count: GPT_ENTRIES,
        entry_size: GPT_ENTRY_SIZE,
        table_crc,
    };
    let sector = |fields: &GptHeaderFields| gpt_header_bytes(block_len, fields);
    vec![
        (backup_entries * block, table.clone()),
        (last * block, sector(&header(last, 1, backup_entries))),
        (GPT_ENTRIES_LBA * block, table),
        (block, sector(&header(1, last, GPT_ENTRIES_LBA))),
        (0, protective_mbr(block_len, last)),
    ]
}

fn mbr_table(
    dev: &dyn BlockDevice,
    slots: &[Slot<'_>],
    ids: &Ids,
    bios_boot: bool,
) -> Result<Written, FormatError> {
    let sector32 = |value: u64| {
        u32::try_from(value).map_err(|_| {
            FormatError::TooLarge(format!("sector {value}: beyond what MBR addresses"))
        })
    };
    let entries = slots
        .iter()
        .map(|slot| {
            Ok((
                slot.mbr_type,
                sector32(slot.part.first_lba)?,
                sector32(slot.part.sectors())?,
            ))
        })
        .collect::<Result<Vec<(u8, u32, u32)>, FormatError>>()?;
    let mut sector = mbr_sector(dev.block_size() as usize, ids.disk_signature, &entries);
    if bios_boot {
        sector[..crate::boot::MBR.len()].copy_from_slice(crate::boot::MBR);
        sector[446] = ACTIVE;
    }
    Ok(vec![(0, sector)])
}

fn table_of(
    dev: &dyn BlockDevice,
    kind: TableKind,
    slots: &[Slot<'_>],
    ids: &Ids,
    bios_boot: bool,
) -> Result<Written, FormatError> {
    match kind {
        TableKind::Gpt => Ok(gpt_table(dev, slots, ids)),
        TableKind::Mbr => mbr_table(dev, slots, ids, bios_boot),
    }
}

fn whole_drive<'a>(
    dev: &dyn BlockDevice,
    kind: TableKind,
    fs: Filesystem,
    label: Option<&'a str>,
    ids: &Ids,
) -> Result<Slot<'a>, FormatError> {
    Ok(Slot {
        part: plan(dev.size(), dev.block_size(), kind)?,
        gpt_type: gpt_type(fs),
        mbr_type: mbr_type(fs),
        guid: ids.partition_guid,
        name: label,
    })
}

const ACTIVE: u8 = 0x80;

pub fn write_table(
    dev: &mut dyn BlockDevice,
    kind: TableKind,
    fs: Filesystem,
    label: Option<&str>,
    ids: &Ids,
    bios_boot: bool,
) -> Result<PartitionPlan, FormatError> {
    if bios_boot && kind == TableKind::Gpt {
        return Err(FormatError::Unsupported(
            "BIOS boot code needs an MBR table".to_owned(),
        ));
    }
    let slot = whole_drive(dev, kind, fs, label, ids)?;
    let part = slot.part;
    write_slots(dev, kind, &[slot], ids, bios_boot)?;
    Ok(part)
}

pub(crate) fn write_slots(
    dev: &mut dyn BlockDevice,
    kind: TableKind,
    slots: &[Slot<'_>],
    ids: &Ids,
    bios_boot: bool,
) -> Result<(), FormatError> {
    let table = table_of(dev, kind, slots, ids, bios_boot)?;
    let block = u64::from(dev.block_size());
    let size = dev.size();
    let first = slots.first().map_or(0, |slot| slot.part.first_lba * block);
    let wiped = (first + ALIGNMENT).min(size);
    zero_range(dev, 0, wiped)?;
    for slot in slots.iter().skip(1) {
        let start = (slot.part.first_lba * block).min(size);
        zero_range(dev, start, ALIGNMENT.min(size - start))?;
    }
    let tail = ALIGNMENT.min(size - wiped);
    zero_range(dev, size - tail, tail)?;
    for (at, bytes) in table {
        dev.write_at(at, &bytes)?;
    }
    Ok(())
}

pub fn verify_table(
    dev: &dyn BlockDevice,
    kind: TableKind,
    fs: Filesystem,
    label: Option<&str>,
    ids: &Ids,
    bios_boot: bool,
) -> Result<(), FormatError> {
    let slot = whole_drive(dev, kind, fs, label, ids)?;
    for (at, bytes) in table_of(dev, kind, &[slot], ids, bios_boot)? {
        if read_range(dev, at, bytes.len() as u64)? != bytes {
            return Err(FormatError::Mismatch(format!(
                "partition table read back differently at byte {at}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::block::{BlockError, MemoryDevice, check_access};
    use crate::partition::chs;
    use crate::partition::{Severity, inspect};

    const MIB: u64 = 1 << 20;

    struct Sparse {
        size: u64,
        sectors: BTreeMap<u64, Vec<u8>>,
    }

    impl BlockDevice for Sparse {
        fn size(&self) -> u64 {
            self.size
        }

        fn block_size(&self) -> u32 {
            512
        }

        fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
            check_access(self.size, 512, offset, buf.len())?;
            for (index, sector) in (offset / 512..).zip(buf.chunks_mut(512)) {
                match self.sectors.get(&index) {
                    Some(data) => sector.copy_from_slice(data),
                    None => sector.fill(0),
                }
            }
            Ok(())
        }

        fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<(), BlockError> {
            check_access(self.size, 512, offset, data.len())?;
            for (index, sector) in (offset / 512..).zip(data.chunks(512)) {
                self.sectors.insert(index, sector.to_vec());
            }
            Ok(())
        }

        fn flush(&mut self) -> Result<(), BlockError> {
            Ok(())
        }
    }

    fn ids() -> Ids {
        Ids::from_seed(b"test")
    }

    fn no_error(dev: &MemoryDevice) -> crate::partition::Layout {
        let layout = inspect(dev).unwrap_or_else(|e| panic!("{e}"));
        let severe: Vec<_> = layout
            .findings
            .iter()
            .filter(|f| f.severity != Severity::Info)
            .collect();
        assert!(severe.is_empty(), "{severe:?}");
        layout
    }

    #[test]
    fn gpt_read_back_without_finding_and_aligned_partition()
    -> Result<(), Box<dyn std::error::Error>> {
        for block in [512u32, 4096] {
            let mut dev = MemoryDevice::new(64 * MIB, block)?;
            let part = write_table(
                &mut dev,
                TableKind::Gpt,
                Filesystem::Fat32,
                Some("KEY"),
                &ids(),
                false,
            )?;
            let layout = no_error(&dev);
            let gpt = layout.gpt.as_ref().ok_or("no GPT")?;
            assert_eq!(gpt.entries.len(), 1);
            assert_eq!(gpt.entries[0].first_lba, part.first_lba);
            assert_eq!(gpt.entries[0].last_lba, part.last_lba);
            assert_eq!(gpt.entries[0].name, "KEY");
            assert_eq!(part.first_lba * u64::from(block), MIB);
            assert!(gpt.backup.is_some());
        }
        Ok(())
    }

    #[test]
    fn mbr_read_back_without_finding() -> Result<(), Box<dyn std::error::Error>> {
        let mut dev = MemoryDevice::new(64 * MIB, 512)?;
        let part = write_table(
            &mut dev,
            TableKind::Mbr,
            Filesystem::Exfat,
            None,
            &ids(),
            false,
        )?;
        let layout = no_error(&dev);
        assert!(layout.gpt.is_none());
        let mbr = layout.mbr.as_ref().ok_or("no MBR")?;
        assert_eq!(mbr.entries.len(), 1);
        assert_eq!(mbr.entries[0].kind, 0x07);
        assert_eq!(u64::from(mbr.entries[0].start_lba), part.first_lba);
        assert_eq!(part.last_lba, 64 * MIB / 512 - 1);
        let entry = &dev.as_bytes()[446..462];
        assert_eq!(&entry[1..4], &[0x20, 0x21, 0x00], "LBA 2048");
        assert_eq!(&entry[5..8], &chs(part.last_lba)[..]);
        Ok(())
    }

    #[test]
    fn protective_mbr_per_uefi() -> Result<(), Box<dyn std::error::Error>> {
        for (bytes, end) in [(64 * MIB, chs(64 * MIB / 512 - 1)), (16 << 30, [0xFF; 3])] {
            let mut dev = Sparse {
                size: bytes,
                sectors: BTreeMap::new(),
            };
            write_table(
                &mut dev,
                TableKind::Gpt,
                Filesystem::Fat32,
                None,
                &ids(),
                false,
            )?;
            let mut sector = [0u8; 512];
            dev.read_at(0, &mut sector)?;
            assert_eq!(&sector[440..444], &[0; 4], "signature");
            assert_eq!(sector[446], 0, "{bytes}");
            assert_eq!(&sector[447..450], &[0x00, 0x02, 0x00], "{bytes}");
            assert_eq!(sector[450], MBR_PROTECTIVE);
            assert_eq!(&sector[451..454], &end, "{bytes}");
            assert_eq!(
                u32::from_le_bytes([sector[454], sector[455], sector[456], sector[457]]),
                1
            );
        }
        Ok(())
    }

    #[test]
    fn too_long_gpt_name_keeps_its_utf16_pairs_whole() -> Result<(), Box<dyn std::error::Error>> {
        let name = format!("{}{}", "A".repeat(35), '\u{10400}');
        let mut dev = MemoryDevice::new(64 * MIB, 512)?;
        write_table(
            &mut dev,
            TableKind::Gpt,
            Filesystem::Fat32,
            Some(&name),
            &ids(),
            false,
        )?;
        let layout = no_error(&dev);
        let gpt = layout.gpt.as_ref().ok_or("no GPT")?;
        assert_eq!(gpt.entries[0].name, "A".repeat(35));
        Ok(())
    }

    #[test]
    fn bootable_mbr_carries_the_code_and_an_active_partition()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut dev = MemoryDevice::new(64 * MIB, 512)?;
        write_table(
            &mut dev,
            TableKind::Mbr,
            Filesystem::Fat32,
            None,
            &ids(),
            false,
        )?;
        let verify = |dev: &MemoryDevice, boots| {
            verify_table(dev, TableKind::Mbr, Filesystem::Fat32, None, &ids(), boots)
        };
        assert!(verify(&dev, true).is_err());
        write_table(
            &mut dev,
            TableKind::Mbr,
            Filesystem::Fat32,
            None,
            &ids(),
            true,
        )?;
        no_error(&dev);
        verify(&dev, true)?;
        let sector = &dev.as_bytes()[..512];
        assert_eq!(&sector[..440], &crate::boot::MBR[..]);
        assert_eq!(sector[446], 0x80);
        assert_eq!(sector[440..444], ids().disk_signature.to_le_bytes());
        Ok(())
    }

    #[test]
    fn a_table_read_back_with_one_wrong_byte_is_refused() -> Result<(), Box<dyn std::error::Error>>
    {
        for (kind, sectors) in [
            (TableKind::Mbr, &[0][..]),
            (TableKind::Gpt, &[0, 1, 2, 33, 131_039, 131_070, 131_071]),
        ] {
            let mut dev = MemoryDevice::new(64 * MIB, 512)?;
            let written = |dev: &MemoryDevice| {
                verify_table(dev, kind, Filesystem::Exfat, Some("KEY"), &ids(), false)
            };
            write_table(
                &mut dev,
                kind,
                Filesystem::Exfat,
                Some("KEY"),
                &ids(),
                false,
            )?;
            written(&dev)?;
            for sector in sectors {
                let mut bytes = read_range(&dev, sector * 512, 512)?;
                bytes[460] ^= 1;
                dev.write_at(sector * 512, &bytes)?;
                assert!(
                    matches!(written(&dev), Err(FormatError::Mismatch(_))),
                    "{kind:?}, sector {sector}"
                );
                bytes[460] ^= 1;
                dev.write_at(sector * 512, &bytes)?;
            }
            written(&dev)?;
        }
        Ok(())
    }

    #[test]
    fn gpt_refuses_bios_code() -> Result<(), Box<dyn std::error::Error>> {
        let mut dev = MemoryDevice::new(64 * MIB, 512)?;
        let result = write_table(
            &mut dev,
            TableKind::Gpt,
            Filesystem::Fat32,
            None,
            &ids(),
            true,
        );
        assert!(matches!(result, Err(FormatError::Unsupported(_))));
        assert!(dev.as_bytes().iter().all(|b| *b == 0));
        Ok(())
    }

    #[test]
    fn going_from_gpt_to_mbr_leaves_no_backup() -> Result<(), Box<dyn std::error::Error>> {
        let mut dev = MemoryDevice::new(64 * MIB, 512)?;
        write_table(
            &mut dev,
            TableKind::Gpt,
            Filesystem::Fat32,
            None,
            &ids(),
            false,
        )?;
        write_table(
            &mut dev,
            TableKind::Mbr,
            Filesystem::Fat32,
            None,
            &ids(),
            false,
        )?;
        assert!(no_error(&dev).gpt.is_none());
        let end = &dev.as_bytes()[usize::try_from(63 * MIB)?..];
        assert!(end.iter().all(|b| *b == 0));
        Ok(())
    }

    #[test]
    fn old_signature_at_the_partition_start_is_erased() -> Result<(), Box<dyn std::error::Error>> {
        let mut dev = MemoryDevice::from_bytes(vec![0xAB; usize::try_from(8 * MIB)?], 512)?;
        write_table(
            &mut dev,
            TableKind::Mbr,
            Filesystem::Ext4,
            None,
            &ids(),
            false,
        )?;
        let begin = usize::try_from(MIB)?;
        assert!(dev.as_bytes()[begin..begin * 2].iter().all(|b| *b == 0));
        Ok(())
    }

    #[test]
    fn plan_refuses_too_small_and_mbr_too_large() {
        assert!(matches!(
            plan(MIB, 512, TableKind::Gpt),
            Err(FormatError::TooSmall(_))
        ));
        assert!(matches!(
            plan(4 << 40, 512, TableKind::Mbr),
            Err(FormatError::TooLarge(_))
        ));
        assert!(plan(4 << 40, 512, TableKind::Gpt).is_ok());
    }

    #[test]
    fn same_seed_same_bytes() -> Result<(), Box<dyn std::error::Error>> {
        let mut a = MemoryDevice::new(8 * MIB, 512)?;
        let mut b = MemoryDevice::new(8 * MIB, 512)?;
        write_table(
            &mut a,
            TableKind::Gpt,
            Filesystem::Fat32,
            None,
            &ids(),
            false,
        )?;
        write_table(
            &mut b,
            TableKind::Gpt,
            Filesystem::Fat32,
            None,
            &ids(),
            false,
        )?;
        assert!(a.as_bytes() == b.as_bytes());
        Ok(())
    }
}
