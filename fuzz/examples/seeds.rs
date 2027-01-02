// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;
use std::{env, fs, io};

use bonk_core::codec::sevenzip::testing::{DUMMY, EMPTY_FILE};
use bonk_core::codec::sevenzip::testing::{empty_image, repeated_checksums, repeated_empty_files};
use bonk_core::efi::LOADERS;
use bonk_core::fat::Kind;
use bonk_core::fat::testing::small;
use bonk_core::partition::testing::{ESP, LINUX, crowded_gpt, gpt_image};
use bonk_core::pe::testing::{ARM64, X86_64, name, pe};
use bonk_core::udf::testing::{deep, image, image_with_attributes};

const CROWD: u64 = 1024;
const HEAD: usize = 1024 + 128 * CROWD as usize;

fn overlapping_partitions(kind: [u8; 16]) -> Vec<u8> {
    let mut head = crowded_gpt(CROWD, kind, |_| (34, 2000));
    head.truncate(HEAD);
    head
}

fn crowd_of_efi_partitions() -> Vec<u8> {
    let misnamed = pe(ARM64, &vec![0; 400 << 10]);
    let path = format!("EFI/BOOT/{}", LOADERS[0].file);
    let volume = small(Kind::Fat12, &[(path.as_str(), &misnamed)]).image;
    let first = HEAD as u64 / 512;
    let mut disk = crowded_gpt(CROWD, ESP, |index| (first + index, 8192));
    disk.truncate(HEAD);
    disk.extend(volume);
    disk
}

fn reused_disks(partitioned: &[u8]) -> [Vec<u8>; 2] {
    let fat = small(Kind::Fat12, &[]).image;
    let mut formatted = partitioned.to_vec();
    formatted[..34 * 512].fill(0);
    formatted[..512].copy_from_slice(&fat[..512]);
    let mut hybrid = partitioned.to_vec();
    hybrid[450] = 0x83;
    hybrid[454..458].copy_from_slice(&201u32.to_le_bytes());
    hybrid[458..462].copy_from_slice(&55u32.to_le_bytes());
    [formatted, hybrid].map(|disk| [vec![3], disk].concat())
}

fn main() -> io::Result<()> {
    let corpus = env::args()
        .nth(1)
        .ok_or_else(|| io::Error::other("usage: seeds <corpus folder>"))?;
    let repair = gpt_image(256, &[(40, 100, ESP, "EFI"), (101, 200, LINUX, "root")]);
    let [formatted, hybrid] = reused_disks(&repair);
    let shim = pe(X86_64, &name("Shim Signer"));
    let seeds: [(&str, &str, Vec<u8>); 16] = [
        (
            "partition_inspect",
            "overlaps",
            [vec![0], overlapping_partitions(LINUX)].concat(),
        ),
        (
            "sevenzip_source",
            "empty-files",
            repeated_empty_files(1 << 20, 1 << 14),
        ),
        (
            "sevenzip_source",
            "checksums",
            repeated_checksums(1 << 14, 1 << 14),
        ),
        (
            "sevenzip_source",
            "padding",
            empty_image(&[&DUMMY[..], &EMPTY_FILE, &DUMMY].concat()),
        ),
        ("udf_tree", "small", image()),
        ("udf_tree", "attributes", image_with_attributes(u32::MAX)),
        ("udf_tree", "deep", deep(31, 8000)),
        ("efi_loaders", "crowd", crowd_of_efi_partitions()),
        ("analysis", "crowd", overlapping_partitions(ESP)),
        ("pe_signer", "shim", shim),
        ("gpt_repair", "disk", [vec![3], repair].concat()),
        ("gpt_repair", "formatted", formatted),
        ("gpt_repair", "hybrid", hybrid),
        ("exfat_edit", "first-cluster", [2, 0x94, 0, 1].repeat(256)),
        ("vault_detect", "table", [0, 0x40, 4, 0].repeat(256)),
        (
            "vault_families",
            "default",
            include_bytes!("../../crates/bonk-core/src/vault/families.json").to_vec(),
        ),
    ];
    for (target, seed, bytes) in seeds {
        let folder = Path::new(&corpus).join(target);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join(format!("made-{seed}")), bytes)?;
    }
    Ok(())
}
