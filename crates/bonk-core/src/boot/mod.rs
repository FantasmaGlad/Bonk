// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

pub const MBR: &[u8; 440] = include_bytes!("mbr.bin");

pub const VBR: &[u8; 512] = include_bytes!("vbr.bin");

pub const STAGE2: &[u8; 4096] = include_bytes!("stage2.bin");

pub const STAGE2_SECTOR: u32 = 9;

pub const SECTOR: u32 = 512;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fat32_sector_jumps_over_the_bpb_and_carries_its_signature() {
        assert_eq!(&VBR[..3], &[0xeb, 0x58, 0x90]);
        assert!(VBR[3..0x5a].iter().all(|&octet| octet == 0));
        assert_eq!(&VBR[510..], &[0x55, 0xaa]);
    }

    #[test]
    fn second_stage_ends_with_the_signature_the_boot_sector_checks() {
        assert_eq!(&STAGE2[4092..], b"BNK2");
    }

    #[test]
    fn second_stage_fits_in_the_free_reserved_area() {
        let sectors = STAGE2.len() as u32 / 512;
        assert_eq!(sectors, 8);
        assert!(STAGE2_SECTOR + sectors <= 32);
    }
}
