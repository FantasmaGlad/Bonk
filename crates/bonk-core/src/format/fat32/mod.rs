// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

pub mod tree;

use crate::bytes::{put_u16, put_u32};
use schemars::JsonSchema;
use serde::Serialize;

use crate::block::BlockDevice;
use crate::format::{ALIGNMENT, FormatError, zero_range};
use crate::read_at::read_range;

const RESERVED: u64 = 32;
pub(super) const FATS: u64 = 2;
pub(super) const ROOT_CLUSTER: u32 = 2;
const FSINFO_SECTOR: u64 = 1;
const BACKUP_BOOT_SECTOR: u64 = 6;
const MIN_CLUSTERS: u64 = 65_525;
const MAX_CLUSTERS: u64 = 0x0FFF_FFF5;
const MEDIA: u8 = 0xF8;
const NO_LABEL: &[u8; 11] = b"NO NAME    ";

/// Volume shape, computed without touching the drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Geometry {
    pub cluster_bytes: u32,
    pub clusters: u64,
    pub reserved_sectors: u64,
    pub fat_sectors: u64,
}

fn cluster_bytes_for(volume_bytes: u64) -> u32 {
    const SECTOR: u64 = 512;
    match volume_bytes / SECTOR {
        n if n <= 532_480 => 512,
        n if n <= 16_777_216 => 4096,
        n if n <= 33_554_432 => 8192,
        n if n <= 67_108_864 => 16_384,
        _ => 32_768,
    }
}

pub fn geometry(sectors: u64, block: u32) -> Result<Geometry, FormatError> {
    if !block.is_power_of_two() || !(512..=4096).contains(&block) {
        return Err(FormatError::Unsupported(format!(
            "FAT32 needs sectors of 512 to 4096 bytes, not {block}"
        )));
    }
    let block64 = u64::from(block);
    let volume_bytes = sectors.saturating_mul(block64);
    if u32::try_from(sectors).is_err() {
        return Err(FormatError::TooLarge(format!(
            "FAT32 cannot address {volume_bytes} bytes with sectors of {block} bytes"
        )));
    }
    let cluster_bytes = cluster_bytes_for(volume_bytes).max(block);
    let per_cluster = u64::from(cluster_bytes / block);
    let fat_sectors = super::fat_blocks(sectors, per_cluster, block64);
    let start = RESERVED + FATS * fat_sectors;
    let aligned = (start * block64).next_multiple_of(ALIGNMENT) / block64;
    let reserved_sectors = RESERVED + (aligned - start);
    let clusters = sectors.saturating_sub(aligned) / per_cluster;
    if clusters < MIN_CLUSTERS {
        return Err(FormatError::TooSmall(format!(
            "{volume_bytes} bytes: too small for FAT32 ({clusters} clusters, at least {MIN_CLUSTERS})"
        )));
    }
    if clusters > MAX_CLUSTERS {
        return Err(FormatError::TooLarge(format!(
            "{volume_bytes} bytes: too large for FAT32"
        )));
    }
    Ok(Geometry {
        cluster_bytes,
        clusters,
        reserved_sectors,
        fat_sectors,
    })
}

pub(super) fn narrow<T: TryFrom<u64>>(value: u64) -> Result<T, FormatError> {
    T::try_from(value).map_err(|_| FormatError::TooLarge(format!("{value}: too large for FAT32")))
}

pub(super) fn label_field(label: Option<&str>) -> [u8; 11] {
    let mut field = *NO_LABEL;
    if let Some(label) = label {
        field = [b' '; 11];
        for (slot, byte) in field.iter_mut().zip(label.bytes()) {
            *slot = byte;
        }
    }
    field
}

#[derive(Debug, Clone, Copy)]
pub struct Volume<'a> {
    pub first_lba: u64,
    pub sectors: u64,
    pub label: Option<&'a str>,
    pub volume_id: u32,
    pub bios_boot: bool,
}

fn check_bios_boot(block: u32, volume: &Volume<'_>) -> Result<(), FormatError> {
    use crate::boot::SECTOR;
    if volume.bios_boot && block != SECTOR {
        return Err(FormatError::Unsupported(format!(
            "BIOS boot code needs sectors of {SECTOR} bytes, not {block}"
        )));
    }
    if volume.bios_boot && u32::try_from(volume.first_lba).is_err() {
        return Err(FormatError::Unsupported(
            "BIOS boot code finds its volume through a 32-bit start sector".to_owned(),
        ));
    }
    Ok(())
}

const _: () = assert!(
    crate::boot::STAGE2_SECTOR as u64
        + crate::boot::STAGE2.len() as u64 / crate::boot::SECTOR as u64
        <= RESERVED
);

fn boot_sector(block: u32, geo: &Geometry, volume: &Volume<'_>) -> Result<Vec<u8>, FormatError> {
    let mut s = vec![0u8; block as usize];
    if volume.bios_boot {
        s.copy_from_slice(crate::boot::VBR);
    }
    s[..3].copy_from_slice(&[0xEB, 0x58, 0x90]);
    s[3..11].copy_from_slice(b"MSWIN4.1");
    put_u16(&mut s, 11, narrow(u64::from(block))?);
    s[13] = narrow(u64::from(geo.cluster_bytes / block))?;
    put_u16(&mut s, 14, narrow(geo.reserved_sectors)?);
    s[16] = narrow(FATS)?;
    s[21] = MEDIA;
    put_u16(&mut s, 24, 63);
    put_u16(&mut s, 26, 255);
    put_u32(&mut s, 28, u32::try_from(volume.first_lba).unwrap_or(0));
    put_u32(&mut s, 32, narrow(volume.sectors)?);
    put_u32(&mut s, 36, narrow(geo.fat_sectors)?);
    put_u32(&mut s, 44, ROOT_CLUSTER);
    put_u16(&mut s, 48, narrow(FSINFO_SECTOR)?);
    put_u16(&mut s, 50, narrow(BACKUP_BOOT_SECTOR)?);
    s[64] = 0x80;
    s[66] = 0x29;
    put_u32(&mut s, 67, volume.volume_id);
    s[71..82].copy_from_slice(&label_field(volume.label));
    s[82..90].copy_from_slice(b"FAT32   ");
    s[510] = 0x55;
    s[511] = 0xAA;
    Ok(s)
}

fn fsinfo_sector(block: u32, free_clusters: u64, next_free: u32) -> Result<Vec<u8>, FormatError> {
    let mut s = vec![0u8; block as usize];
    put_u32(&mut s, 0, 0x4161_5252);
    put_u32(&mut s, 484, 0x6141_7272);
    put_u32(&mut s, 488, narrow(free_clusters)?);
    put_u32(&mut s, 492, next_free);
    s[510] = 0x55;
    s[511] = 0xAA;
    Ok(s)
}

pub(super) const FAT_HEAD: [u32; 3] = [0x0FFF_FF00 | MEDIA as u32, 0x0FFF_FFFF, 0x0FFF_FFFF];

fn first_fat_sector(block: u32) -> Vec<u8> {
    let mut s = vec![0u8; block as usize];
    for (index, entry) in FAT_HEAD.into_iter().enumerate() {
        put_u32(&mut s, index * 4, entry);
    }
    s
}

fn first_root_sector(block: u32, volume: &Volume<'_>) -> Vec<u8> {
    let mut sector = vec![0u8; block as usize];
    if volume.label.is_some() {
        sector[..11].copy_from_slice(&label_field(volume.label));
        sector[11] = 0x08;
    }
    sector
}

pub fn write(dev: &mut dyn BlockDevice, volume: &Volume<'_>) -> Result<Geometry, FormatError> {
    let block = dev.block_size();
    let block64 = u64::from(block);
    let geo = geometry(volume.sectors, block)?;
    check_bios_boot(block, volume)?;
    let at = |sector: u64| (volume.first_lba + sector) * block64;

    let data_start = geo.reserved_sectors + FATS * geo.fat_sectors;
    let root = data_start * block64;
    zero_range(
        dev,
        volume.first_lba * block64,
        root + u64::from(geo.cluster_bytes),
    )?;
    for fat in 0..FATS {
        let sector = geo.reserved_sectors + fat * geo.fat_sectors;
        dev.write_at(at(sector), &first_fat_sector(block))?;
    }
    if volume.label.is_some() {
        dev.write_at(at(data_start), &first_root_sector(block, volume))?;
    }
    write_boot(dev, volume, &geo, 1)?;
    Ok(geo)
}

fn boot_region(
    block: u32,
    volume: &Volume<'_>,
    geo: &Geometry,
    used_clusters: u32,
) -> Result<Vec<(u64, Vec<u8>)>, FormatError> {
    check_bios_boot(block, volume)?;
    let boot = boot_sector(block, geo, volume)?;
    let free = geo.clusters - u64::from(used_clusters);
    let fsinfo = fsinfo_sector(block, free, ROOT_CLUSTER + used_clusters)?;
    let mut third = vec![0u8; block as usize];
    third[510] = 0x55;
    third[511] = 0xAA;
    let mut region = Vec::new();
    if volume.bios_boot {
        let stage = u64::from(crate::boot::STAGE2_SECTOR);
        region.push((stage, crate::boot::STAGE2.to_vec()));
    }
    for start in [BACKUP_BOOT_SECTOR, 0] {
        region.push((start + 1, fsinfo.clone()));
        region.push((start + 2, third.clone()));
        region.push((start, boot.clone()));
    }
    Ok(region)
}

pub(super) fn write_boot(
    dev: &mut dyn BlockDevice,
    volume: &Volume<'_>,
    geo: &Geometry,
    used_clusters: u32,
) -> Result<(), FormatError> {
    let block = dev.block_size();
    for (sector, bytes) in boot_region(block, volume, geo, used_clusters)? {
        dev.write_at((volume.first_lba + sector) * u64::from(block), &bytes)?;
    }
    Ok(())
}

pub fn verify(dev: &dyn BlockDevice, volume: &Volume<'_>) -> Result<(), FormatError> {
    let block = dev.block_size();
    let geo = geometry(volume.sectors, block)?;
    verify_boot(dev, volume, &geo, 1)?;
    let fat = first_fat_sector(block);
    for sector in [geo.reserved_sectors, geo.reserved_sectors + geo.fat_sectors] {
        compare_sector(dev, volume, sector, &fat)?;
    }
    let root = geo.reserved_sectors + FATS * geo.fat_sectors;
    compare_sector(dev, volume, root, &first_root_sector(block, volume))
}

pub(super) fn verify_boot(
    dev: &dyn BlockDevice,
    volume: &Volume<'_>,
    geo: &Geometry,
    used_clusters: u32,
) -> Result<(), FormatError> {
    for (sector, bytes) in boot_region(dev.block_size(), volume, geo, used_clusters)? {
        compare_sector(dev, volume, sector, &bytes)?;
    }
    Ok(())
}

fn compare_sector(
    dev: &dyn BlockDevice,
    volume: &Volume<'_>,
    sector: u64,
    expected: &[u8],
) -> Result<(), FormatError> {
    let block = u64::from(dev.block_size());
    let found = read_range(
        dev,
        (volume.first_lba + sector) * block,
        expected.len() as u64,
    )?;
    if found == expected {
        Ok(())
    } else {
        Err(FormatError::Mismatch(format!(
            "volume sector {sector}: the read-back differs from what was written"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockError, MemoryDevice};

    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;

    fn volume(sectors: u64) -> Volume<'static> {
        Volume {
            first_lba: 2048,
            sectors,
            label: Some("KEY"),
            volume_id: 0x1234_5678,
            bios_boot: false,
        }
    }

    #[test]
    fn bios_code_refuses_a_start_past_32_bits() -> Result<(), FormatError> {
        let far = Volume {
            first_lba: 1 << 32,
            bios_boot: true,
            ..volume(GIB / 512)
        };
        assert!(matches!(
            check_bios_boot(512, &far),
            Err(FormatError::Unsupported(_))
        ));
        let without_code = Volume {
            bios_boot: false,
            ..far
        };
        assert!(check_bios_boot(512, &without_code).is_ok());
        let geo = geometry(without_code.sectors, 512)?;
        let boot = boot_sector(512, &geo, &without_code)?;
        assert_eq!(u32_at(&boot, 28), 0);
        Ok(())
    }

    use crate::bytes::u32_le as u32_at;

    #[test]
    fn cluster_size_per_volume() -> Result<(), FormatError> {
        for (bytes, cluster) in [
            (4 * GIB, 4096),
            (10 * GIB, 8192),
            (20 * GIB, 16_384),
            (64 * GIB, 32_768),
            (512 * GIB, 32_768),
        ] {
            assert_eq!(
                geometry(bytes / 512, 512)?.cluster_bytes,
                cluster,
                "{bytes}"
            );
        }
        Ok(())
    }

    #[test]
    fn data_area_starts_on_a_mib() -> Result<(), FormatError> {
        for sectors in [131_072u64, 8 * GIB / 512, 64 * GIB / 512] {
            let g = geometry(sectors, 512)?;
            let start = (g.reserved_sectors + 2 * g.fat_sectors) * 512;
            assert_eq!(start % MIB, 0, "{sectors}");
            assert!(g.reserved_sectors >= RESERVED);
            assert!(g.fat_sectors * 512 >= (g.clusters + 2) * 4);
        }
        Ok(())
    }

    #[test]
    fn refuses_too_small_and_too_large_without_writing() -> Result<(), BlockError> {
        assert!(matches!(geometry(1000, 512), Err(FormatError::TooSmall(_))));
        assert!(matches!(
            geometry(1 << 33, 512),
            Err(FormatError::TooLarge(_))
        ));
        assert!(matches!(
            geometry(1 << 20, 1 << 17),
            Err(FormatError::Unsupported(_))
        ));
        let mut dev = MemoryDevice::new(MIB, 512)?;
        assert!(write(&mut dev, &volume(100)).is_err());
        assert!(dev.as_bytes().iter().all(|b| *b == 0));
        Ok(())
    }

    #[test]
    fn structures_written_and_read_back() -> Result<(), Box<dyn std::error::Error>> {
        let sectors = 64 * MIB / 512;
        let mut dev = MemoryDevice::new(65 * MIB, 512)?;
        let vol = volume(sectors);
        let geo = write(&mut dev, &vol)?;
        verify(&dev, &vol)?;
        let base = usize::try_from(vol.first_lba * 512)?;
        let bytes = dev.as_bytes();
        let boot = &bytes[base..base + 512];
        assert_eq!(&boot[82..90], b"FAT32   ");
        assert_eq!(&boot[71..82], b"KEY        ");
        assert_eq!((boot[510], boot[511]), (0x55, 0xAA));
        assert_eq!(u32_at(boot, 28), 2048);
        assert_eq!(&bytes[base + 6 * 512..base + 7 * 512], boot);
        let fsinfo = &bytes[base + 512..base + 1024];
        assert_eq!(u32_at(fsinfo, 0), 0x4161_5252);
        assert_eq!(u64::from(u32_at(fsinfo, 488)), geo.clusters - 1);
        let fat = base + usize::try_from(geo.reserved_sectors * 512)?;
        assert_eq!(u32_at(bytes, fat + 8), 0x0FFF_FFFF);
        let root = fat + usize::try_from(2 * geo.fat_sectors * 512)?;
        assert_eq!(&bytes[root..root + 11], b"KEY        ");
        assert_eq!(bytes[root + 11], 0x08);
        Ok(())
    }

    #[test]
    fn every_written_structure_is_read_back() -> Result<(), Box<dyn std::error::Error>> {
        let mut dev = MemoryDevice::new(65 * MIB, 512)?;
        let vol = volume(64 * MIB / 512);
        let geo = write(&mut dev, &vol)?;
        let root = geo.reserved_sectors + FATS * geo.fat_sectors;
        for sector in [0, 1, 2, 6, 7, 8, geo.reserved_sectors, root] {
            let at = (vol.first_lba + sector) * 512;
            let mut bytes = read_range(&dev, at, 512)?;
            bytes[4] ^= 1;
            dev.write_at(at, &bytes)?;
            assert!(verify(&dev, &vol).is_err(), "sector {sector}");
            bytes[4] ^= 1;
            dev.write_at(at, &bytes)?;
        }
        verify(&dev, &vol)?;
        Ok(())
    }

    #[test]
    fn bootable_volume_carries_bios_code_and_second_stage() -> Result<(), Box<dyn std::error::Error>>
    {
        let sectors = 64 * MIB / 512;
        let mut dev = MemoryDevice::new(65 * MIB, 512)?;
        let vol = Volume {
            bios_boot: true,
            ..volume(sectors)
        };
        write(&mut dev, &vol)?;
        verify(&dev, &vol)?;
        let base = usize::try_from(vol.first_lba * 512)?;
        let bytes = dev.as_bytes();
        let boot = &bytes[base..base + 512];
        assert_eq!(&boot[..3], &crate::boot::VBR[..3]);
        assert_eq!(&boot[90..], &crate::boot::VBR[90..]);
        assert_eq!(&boot[82..90], b"FAT32   ");
        assert_eq!(u32_at(boot, 28), 2048);
        assert_eq!(&bytes[base + 6 * 512..base + 7 * 512], boot);
        let stage2 = base + crate::boot::STAGE2_SECTOR as usize * 512;
        assert_eq!(&bytes[stage2..stage2 + 4096], &crate::boot::STAGE2[..]);

        let mut altered = bytes.to_vec();
        altered[stage2 + 100] ^= 0xFF;
        let altered = MemoryDevice::from_bytes(altered, 512)?;
        assert!(matches!(
            verify(&altered, &vol),
            Err(FormatError::Mismatch(_))
        ));
        Ok(())
    }

    #[test]
    fn bios_code_refused_outside_512_byte_sectors() -> Result<(), Box<dyn std::error::Error>> {
        let mut dev = MemoryDevice::new(513 * MIB, 4096)?;
        let vol = Volume {
            first_lba: 256,
            bios_boot: true,
            ..volume(512 * MIB / 4096)
        };
        assert!(matches!(
            write(&mut dev, &vol),
            Err(FormatError::Unsupported(_))
        ));
        assert!(dev.as_bytes().iter().all(|b| *b == 0));
        Ok(())
    }

    #[test]
    fn without_a_label_no_volume_entry() -> Result<(), Box<dyn std::error::Error>> {
        let sectors = 64 * MIB / 512;
        let mut dev = MemoryDevice::new(65 * MIB, 512)?;
        let vol = Volume {
            label: None,
            ..volume(sectors)
        };
        let geo = write(&mut dev, &vol)?;
        let base = usize::try_from(vol.first_lba * 512)?;
        let bytes = dev.as_bytes();
        assert_eq!(&bytes[base + 71..base + 82], NO_LABEL);
        let root = base + usize::try_from((geo.reserved_sectors + 2 * geo.fat_sectors) * 512)?;
        assert_eq!(bytes[root], 0);
        Ok(())
    }

    #[test]
    fn media_returning_something_else_is_detected() -> Result<(), Box<dyn std::error::Error>> {
        let sectors = 64 * MIB / 512;
        let mut dev = MemoryDevice::new(65 * MIB, 512)?;
        let vol = volume(sectors);
        write(&mut dev, &vol)?;
        let mut altered = dev.as_bytes().to_vec();
        altered[usize::try_from(vol.first_lba * 512)?] ^= 0xFF;
        let dev = MemoryDevice::from_bytes(altered, 512)?;
        assert!(matches!(verify(&dev, &vol), Err(FormatError::Mismatch(_))));
        Ok(())
    }

    #[test]
    fn sectors_of_4096_bytes() -> Result<(), Box<dyn std::error::Error>> {
        let sectors = 512 * MIB / 4096;
        let mut dev = MemoryDevice::new(513 * MIB, 4096)?;
        let vol = Volume {
            first_lba: 256,
            ..volume(sectors)
        };
        let geo = write(&mut dev, &vol)?;
        assert_eq!(geo.cluster_bytes, 4096);
        verify(&dev, &vol)?;
        Ok(())
    }
}
