use schemars::JsonSchema;
use serde::Serialize;

use crate::block::{DEFAULT_BLOCK_SIZE, MemoryDevice};
use crate::eltorito;
use crate::iso9660::{self, PRIMARY_DESCRIPTOR, is_descriptor};
use crate::partition::{ESP_GUID_TEXT, Layout, MBR_ESP, MBR_PROTECTIVE, inspect};

/// Image head that [`analyze`] needs: some hybrid images put their partition tables far in.
pub const HEAD_LEN: usize = 1 << 20;

const ISO_SECTOR: usize = iso9660::SECTOR as usize;
const ISO_DESCRIPTORS: usize = (iso9660::FIRST_DESCRIPTOR * iso9660::SECTOR) as usize;
/// Enough descriptors to reach the UDF ones, which follow ISO 9660.
const ISO_DESCRIPTORS_SCANNED: usize = 16;

/// What the image is, written as is to a drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageKind {
    /// ISO 9660 that also carries disk boot: boots when written as is.
    HybridIso,
    /// Disk image with BIOS boot or an EFI system partition.
    BootableDisk,
    /// Partition table without PC boot: ARM board, or plain data.
    DataDisk,
    /// ISO 9660 without disk boot: boots from a DVD, not when written as is to a drive.
    PlainIso,
    /// Nothing recognized.
    Unknown,
}

/// Result of the analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ImageReport {
    pub kind: ImageKind,
    /// The BIOS firmware will find boot code.
    pub bios: bool,
    /// The UEFI firmware will find an EFI system partition.
    pub uefi: bool,
    /// Presence of UDF descriptors, typical of Windows installation ISOs.
    pub udf: bool,
    pub el_torito: bool,
    /// Size the image structure declares, if it declares one.
    pub declared_bytes: Option<u64>,
    /// The image is shorter than it declares (`None`: real size unknown, compressed image).
    pub truncated: Option<bool>,
}

impl ImageReport {
    #[must_use]
    pub fn is_writable_as_is(&self) -> bool {
        matches!(
            self.kind,
            ImageKind::HybridIso | ImageKind::BootableDisk | ImageKind::DataDisk
        )
    }
}

struct Iso {
    declared_bytes: Option<u64>,
    udf: bool,
}

/// ISO 9660 volume descriptors (ECMA-119 §8), and UDF recognition (ECMA-167).
fn read_iso(head: &[u8]) -> Option<Iso> {
    let primary = head.get(ISO_DESCRIPTORS..ISO_DESCRIPTORS + ISO_SECTOR)?;
    if !is_descriptor(primary, PRIMARY_DESCRIPTOR) {
        return None;
    }
    let space = u64::from(u32::from_le_bytes([
        primary[80],
        primary[81],
        primary[82],
        primary[83],
    ]));
    let block = u64::from(u16::from_le_bytes([primary[128], primary[129]]));
    let udf = (0..ISO_DESCRIPTORS_SCANNED).any(|i| {
        head.get(ISO_DESCRIPTORS + i * ISO_SECTOR + 1..ISO_DESCRIPTORS + i * ISO_SECTOR + 6)
            .is_some_and(|id| id == b"NSR02" || id == b"NSR03")
    });
    Some(Iso {
        declared_bytes: Some(space * block).filter(|n| *n > 0),
        udf,
    })
}

fn has_bios_code(head: &[u8], layout: &Layout) -> bool {
    layout.mbr.as_ref().is_some_and(|m| m.signature_valid)
        && head
            .get(..440)
            .is_some_and(|code| code.iter().any(|b| *b != 0))
}

fn has_esp(layout: &Layout) -> bool {
    let in_gpt = layout.gpt.as_ref().is_some_and(|g| {
        g.entries
            .iter()
            .any(|e| e.type_guid.eq_ignore_ascii_case(ESP_GUID_TEXT))
    });
    in_gpt
        || layout
            .mbr
            .as_ref()
            .is_some_and(|m| m.entries.iter().any(|e| e.kind == MBR_ESP))
}

fn has_partition_table(layout: &Layout) -> bool {
    layout.gpt.as_ref().is_some_and(|g| g.primary.is_some())
        || layout
            .mbr
            .as_ref()
            .is_some_and(|m| m.signature_valid && !m.entries.is_empty())
}

/// Content end from the GPT backup header or the MBR partitions in the sector size the GPT reveals (512
/// without GPT); a protective MBR covers a whole disk, not the image, so it is ignored.
fn declared_by_tables(layout: &Layout) -> Option<u64> {
    let block = u64::from(layout.logical_block_size);
    let by_gpt = layout
        .gpt
        .as_ref()
        .and_then(|g| g.primary.as_ref())
        .filter(|h| h.header_crc_ok && h.alternate_lba > 1)
        // Read from the image: an overflow must not pass for a small size.
        .map(|h| h.alternate_lba.saturating_add(1).saturating_mul(block));
    let by_mbr = layout
        .mbr
        .as_ref()
        .filter(|m| m.signature_valid)
        .and_then(|m| {
            m.entries
                .iter()
                .filter(|e| e.kind != MBR_PROTECTIVE && e.sectors > 0)
                .map(|e| (u64::from(e.start_lba) + u64::from(e.sectors)) * block)
                .max()
        });
    by_gpt.or(by_mbr)
}

pub(crate) fn head_layout(head: &[u8]) -> Option<Layout> {
    let block = DEFAULT_BLOCK_SIZE as usize;
    let usable = head.len() - head.len() % block;
    MemoryDevice::from_bytes(head[..usable].to_vec(), DEFAULT_BLOCK_SIZE)
        .ok()
        .and_then(|dev| inspect(&dev).ok())
}

#[must_use]
pub fn analyze(head: &[u8], real_len: Option<u64>) -> ImageReport {
    let layout = head_layout(head);
    let iso = read_iso(head);
    let (bios, uefi, table) = layout.as_ref().map_or((false, false, false), |l| {
        (has_bios_code(head, l), has_esp(l), has_partition_table(l))
    });
    let bootable = bios || uefi;
    let kind = match (&iso, bootable, table) {
        (Some(_), true, _) => ImageKind::HybridIso,
        (Some(_), false, _) => ImageKind::PlainIso,
        (None, true, _) => ImageKind::BootableDisk,
        (None, false, true) => ImageKind::DataDisk,
        (None, false, false) => ImageKind::Unknown,
    };
    let by_iso = iso.as_ref().and_then(|i| i.declared_bytes);
    let by_tables = layout.as_ref().and_then(declared_by_tables);
    let declared_bytes = by_iso.into_iter().chain(by_tables).max();
    ImageReport {
        kind,
        bios,
        uefi,
        udf: iso.as_ref().is_some_and(|i| i.udf),
        el_torito: iso.is_some() && eltorito::announced(head),
        declared_bytes,
        truncated: real_len.map(|len| declared_bytes.is_some_and(|needed| len < needed)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Vec<u8> {
        vec![0u8; HEAD_LEN]
    }

    fn with_iso(image: &mut [u8], sectors: u32) {
        let primary = &mut image[ISO_DESCRIPTORS..ISO_DESCRIPTORS + ISO_SECTOR];
        primary[0] = 1;
        primary[1..6].copy_from_slice(b"CD001");
        primary[80..84].copy_from_slice(&sectors.to_le_bytes());
        primary[128..130].copy_from_slice(&2048u16.to_le_bytes());
    }

    fn with_mbr_entry(image: &mut [u8], kind: u8, start: u32, sectors: u32) {
        image[446 + 4] = kind;
        image[446 + 8..446 + 12].copy_from_slice(&start.to_le_bytes());
        image[446 + 12..446 + 16].copy_from_slice(&sectors.to_le_bytes());
        image[510] = 0x55;
        image[511] = 0xAA;
    }

    fn with_boot_code(image: &mut [u8]) {
        image[0] = 0xEB;
        image[510] = 0x55;
        image[511] = 0xAA;
    }

    #[test]
    fn arbitrary_data_is_not_a_bootable_image() {
        let report = analyze(&[0x5A; 4096], Some(4096));
        assert_eq!(report.kind, ImageKind::Unknown);
        assert!(!report.is_writable_as_is());
        assert_eq!(analyze(&[], None).kind, ImageKind::Unknown);
    }

    #[test]
    fn iso_without_disk_boot_is_refused() {
        let mut image = blank();
        with_iso(&mut image, 512);
        let report = analyze(&image, Some(HEAD_LEN as u64));
        assert_eq!(report.kind, ImageKind::PlainIso);
        assert!(!report.is_writable_as_is());
        assert_eq!(report.truncated, Some(false));
    }

    #[test]
    fn udf_iso_is_reported() {
        let mut image = blank();
        with_iso(&mut image, 512);
        image[ISO_DESCRIPTORS + 2 * ISO_SECTOR + 1..ISO_DESCRIPTORS + 2 * ISO_SECTOR + 6]
            .copy_from_slice(b"NSR03");
        let report = analyze(&image, Some(HEAD_LEN as u64));
        assert_eq!(report.kind, ImageKind::PlainIso);
        assert!(report.udf);
    }

    #[test]
    fn el_torito_boot_record_is_reported() {
        let mut image = blank();
        with_iso(&mut image, 512);
        assert!(!analyze(&image, None).el_torito);
        let record = &mut image[ISO_DESCRIPTORS + ISO_SECTOR..ISO_DESCRIPTORS + 2 * ISO_SECTOR];
        record[1..6].copy_from_slice(b"CD001");
        record[6] = 1;
        record[7..30].copy_from_slice(b"EL TORITO SPECIFICATION");
        let report = analyze(&image, None);
        assert_eq!(report.kind, ImageKind::PlainIso);
        assert!(report.el_torito);
    }

    #[test]
    fn iso_with_boot_code_is_hybrid_in_bios() {
        let mut image = blank();
        with_iso(&mut image, 512);
        with_boot_code(&mut image);
        let report = analyze(&image, Some(HEAD_LEN as u64));
        assert_eq!(report.kind, ImageKind::HybridIso);
        assert!(report.bios);
        assert!(!report.uefi);
    }

    #[test]
    fn efi_system_partition_gives_uefi_boot() {
        let mut image = blank();
        with_mbr_entry(&mut image, MBR_ESP, 64, 2048);
        let report = analyze(&image, Some(HEAD_LEN as u64));
        assert_eq!(report.kind, ImageKind::BootableDisk);
        assert!(report.uefi);
        assert!(!report.bios);
    }

    #[test]
    fn table_without_boot_code_is_an_accepted_data_image() {
        let mut image = blank();
        with_mbr_entry(&mut image, 0x0C, 8192, 100);
        let report = analyze(&image, None);
        assert_eq!(report.kind, ImageKind::DataDisk);
        assert!(report.is_writable_as_is());
        assert_eq!(report.truncated, None);
    }

    #[test]
    fn image_shorter_than_announced_is_truncated() {
        let mut image = blank();
        with_iso(&mut image, 10_000);
        with_boot_code(&mut image);
        let report = analyze(&image, Some(HEAD_LEN as u64));
        assert_eq!(report.declared_bytes, Some(10_000 * 2048));
        assert_eq!(report.truncated, Some(true));
        assert_eq!(analyze(&image, None).truncated, None);
        assert_eq!(analyze(&image, Some(10_000 * 2048)).truncated, Some(false));
        assert_eq!(analyze(&image, Some(10_001 * 2048)).truncated, Some(false));
    }

    #[test]
    fn mbr_partition_past_the_image_says_it_is_truncated() {
        let mut image = blank();
        with_mbr_entry(&mut image, MBR_ESP, 64, 1 << 20);
        let report = analyze(&image, Some(HEAD_LEN as u64));
        assert_eq!(report.truncated, Some(true));
    }

    #[test]
    fn protective_mbr_does_not_count_as_size() {
        let mut image = blank();
        with_mbr_entry(&mut image, MBR_PROTECTIVE, 1, u32::MAX);
        let report = analyze(&image, Some(HEAD_LEN as u64));
        assert_eq!(report.declared_bytes, None);
        assert_eq!(report.truncated, Some(false));
    }

    fn with_gpt_alternate(image: &mut [u8], alternate_lba: u64) {
        with_mbr_entry(image, MBR_PROTECTIVE, 1, 2047);
        let entries = vec![0u8; 128 * 128];
        let mut h = vec![0u8; 92];
        h[..8].copy_from_slice(b"EFI PART");
        h[8..12].copy_from_slice(&0x10000u32.to_le_bytes());
        h[12..16].copy_from_slice(&92u32.to_le_bytes());
        h[24..32].copy_from_slice(&1u64.to_le_bytes());
        h[32..40].copy_from_slice(&alternate_lba.to_le_bytes());
        h[40..48].copy_from_slice(&34u64.to_le_bytes());
        h[48..56].copy_from_slice(&2000u64.to_le_bytes());
        h[72..80].copy_from_slice(&2u64.to_le_bytes());
        h[80..84].copy_from_slice(&128u32.to_le_bytes());
        h[84..88].copy_from_slice(&128u32.to_le_bytes());
        h[88..92].copy_from_slice(&crate::partition::crc32(&entries).to_le_bytes());
        let crc = crate::partition::crc32(&h);
        h[16..20].copy_from_slice(&crc.to_le_bytes());
        image[512..604].copy_from_slice(&h);
    }

    #[test]
    fn mbr_of_a_4_kib_sector_image_counts_in_4_kib() {
        let mut image = blank();
        image[4096..4104].copy_from_slice(b"EFI PART");
        with_mbr_entry(&mut image, 0x0C, 256, 768);
        let report = analyze(&image, Some(1 << 20));
        assert_eq!(report.declared_bytes, Some(4 << 20));
        assert_eq!(report.truncated, Some(true));
    }

    #[test]
    fn absurd_backup_position_does_not_pass_for_a_size() {
        for alternate in [u64::MAX, u64::MAX / 2] {
            let mut image = blank();
            with_gpt_alternate(&mut image, alternate);
            let report = analyze(&image, Some(HEAD_LEN as u64));
            assert_eq!(report.truncated, Some(true), "{alternate}");
            assert_eq!(report.declared_bytes, Some(u64::MAX), "{alternate}");
        }
    }
}
