// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::raw::*;

fn tag(sector: &mut [u8], id: u16) {
    sector[0..2].copy_from_slice(&id.to_le_bytes());
    sector[2] = 2;
    let sum = sector[..16]
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 4)
        .fold(0u8, |s, (_, b)| s.wrapping_add(*b));
    sector[4] = sum;
}

fn fid(characteristics: u8, name: &str, block: u32) -> Vec<u8> {
    let mut encoded = vec![8];
    encoded.extend(name.bytes());
    let name_len = if name.is_empty() { 0 } else { encoded.len() };
    let mut record = vec![0; (38 + name_len + 3) & !3];
    record[18] = characteristics;
    record[19] = name_len as u8;
    record[20..24].copy_from_slice(&2048u32.to_le_bytes());
    record[24..28].copy_from_slice(&block.to_le_bytes());
    record[38..38 + name_len].copy_from_slice(&encoded[..name_len]);
    tag(&mut record, TAG_FILE_ID);
    record
}

const P: usize = 300;
const BLOCK: usize = 2048;

fn block(b: usize) -> usize {
    (P + b) * BLOCK
}

fn volume_descriptors(img: &mut [u8]) {
    let s = 256 * BLOCK;
    img[s + 16..s + 20].copy_from_slice(&(16 * 2048u32).to_le_bytes());
    img[s + 20..s + 24].copy_from_slice(&257u32.to_le_bytes());
    tag(&mut img[s..s + BLOCK], TAG_ANCHOR);
    let s = 257 * BLOCK;
    img[s + 188..s + 192].copy_from_slice(&(P as u32).to_le_bytes());
    tag(&mut img[s..s + BLOCK], TAG_PARTITION);
    let s = 258 * BLOCK;
    img[s + 212..s + 216].copy_from_slice(&2048u32.to_le_bytes());
    img[s + 268..s + 272].copy_from_slice(&1u32.to_le_bytes());
    img[s + 440] = 1;
    tag(&mut img[s..s + BLOCK], TAG_LOGICAL_VOLUME);
    tag(&mut img[259 * BLOCK..260 * BLOCK], TAG_TERMINATOR);
}

fn file_set(img: &mut [u8], root: u32) {
    let s = block(0);
    img[s + 404..s + 408].copy_from_slice(&root.to_le_bytes());
    tag(&mut img[s..s + BLOCK], TAG_FILE_SET);
}

fn extent_entry(img: &mut [u8], entry: usize, data: usize, bytes: &[u8], directory: bool) {
    img[block(data)..block(data) + bytes.len()].copy_from_slice(bytes);
    let s = block(entry);
    if directory {
        img[s + 27] = ICB_DIRECTORY;
    }
    img[s + 56..s + 64].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
    img[s + 172..s + 176].copy_from_slice(&8u32.to_le_bytes());
    img[s + 176..s + 180].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    img[s + 180..s + 184].copy_from_slice(&(data as u32).to_le_bytes());
    tag(&mut img[s..s + BLOCK], TAG_FILE_ENTRY);
}

fn declare(img: &mut [u8], entry: usize, stored: u64, declared: u64) {
    const MAX_EXTENT: u64 = (1 << 30) - BLOCK as u64;
    let s = block(entry);
    let mut covered = stored;
    let mut descriptors = 1;
    while covered < declared {
        let len = MAX_EXTENT.min(declared - covered);
        let at = s + 176 + descriptors * 8;
        img[at..at + 4].copy_from_slice(&(len as u32).to_le_bytes());
        img[at + 4..at + 8].copy_from_slice(&((entry + 1) as u32).to_le_bytes());
        covered += len;
        descriptors += 1;
    }
    img[s + 56..s + 64].copy_from_slice(&declared.to_le_bytes());
    img[s + 172..s + 176].copy_from_slice(&((descriptors * 8) as u32).to_le_bytes());
    tag(&mut img[s..s + BLOCK], TAG_FILE_ENTRY);
}

type Dirs = std::collections::BTreeMap<String, Vec<(String, Option<usize>)>>;

fn tree(files: &[(&str, &[u8])]) -> Dirs {
    let mut dirs = Dirs::new();
    dirs.insert(String::new(), Vec::new());
    for (index, (path, _)) in files.iter().enumerate() {
        let parts: Vec<&str> = path.split('/').collect();
        for depth in 0..parts.len() {
            let leaf = (depth + 1 == parts.len()).then_some(index);
            let entry = (parts[depth].to_owned(), leaf);
            let list = dirs.entry(parts[..depth].join("/")).or_default();
            if !list.contains(&entry) {
                list.push(entry);
            }
        }
    }
    dirs
}

#[must_use]
pub fn build(files: &[(&str, &[u8])]) -> Vec<u8> {
    let sized: Vec<(&str, &[u8], u64)> = files
        .iter()
        .map(|(path, data)| (*path, *data, data.len() as u64))
        .collect();
    build_declared(&sized)
}

#[must_use]
pub fn build_declared(files: &[(&str, &[u8], u64)]) -> Vec<u8> {
    let paths: Vec<(&str, &[u8])> = files.iter().map(|(path, data, _)| (*path, *data)).collect();
    let dirs = tree(&paths);
    let mut next = 1;
    let mut dir_blocks = std::collections::BTreeMap::new();
    for (path, list) in &dirs {
        dir_blocks.insert(path.clone(), next);
        next += 1 + ((list.len() + 1) * 64 * 8).div_ceil(BLOCK);
    }
    let mut file_blocks = Vec::new();
    for (_, data, _) in files {
        file_blocks.push(next);
        next += 1 + data.len().div_ceil(BLOCK).max(1);
    }
    let mut img = vec![0u8; (P + next + 1) * BLOCK];
    for (sector, id, kind) in [(16, b"CD001", 1u8), (17, b"BEA01", 0), (18, b"NSR02", 0)] {
        let s = sector * BLOCK;
        img[s] = kind;
        img[s + 1..s + 6].copy_from_slice(id);
        img[s + 6] = 1;
    }
    volume_descriptors(&mut img);
    file_set(&mut img, dir_blocks[""] as u32);
    for (path, list) in &dirs {
        let entry = dir_blocks[path];
        let mut records = vec![fid(FID_PARENT | FID_DIRECTORY, "", entry as u32)];
        for (name, file) in list {
            records.push(match file {
                Some(index) => fid(0, name, file_blocks[*index] as u32),
                None if path.is_empty() => fid(FID_DIRECTORY, name, dir_blocks[name] as u32),
                None => fid(
                    FID_DIRECTORY,
                    name,
                    dir_blocks[&format!("{path}/{name}")] as u32,
                ),
            });
        }
        extent_entry(&mut img, entry, entry + 1, &records.concat(), true);
    }
    for ((_, data, declared), first) in files.iter().zip(&file_blocks) {
        extent_entry(&mut img, *first, first + 1, data, false);
        if *declared > data.len() as u64 {
            declare(&mut img, *first, data.len() as u64, *declared);
        }
    }
    img
}

const LONGEST_NAME: usize = 254;

#[must_use]
pub fn deep(depth: usize, files: usize) -> Vec<u8> {
    let long = "d".repeat(LONGEST_NAME);
    let file = 1 + 2 * (depth + 1);
    let mut names = Vec::with_capacity(files * 44);
    for _ in 0..files {
        names.extend(fid(0, "f", (file - 1) as u32));
    }
    let mut img = vec![0u8; block(file + 1) + names.len()];
    volume_descriptors(&mut img);
    file_set(&mut img, 1);
    for level in 0..depth {
        let next = fid(FID_DIRECTORY, &long, (2 * level + 3) as u32);
        extent_entry(&mut img, 2 * level + 1, 2 * level + 2, &next, true);
    }
    inline_entry(&mut img, file - 1, b"");
    extent_entry(&mut img, 2 * depth + 1, file, &names, true);
    img
}

fn inline_entry(img: &mut [u8], entry: usize, bytes: &[u8]) {
    let s = block(entry);
    img[s + 34] = 3;
    img[s + 56..s + 64].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
    img[s + 172..s + 176].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    img[s + 176..s + 176 + bytes.len()].copy_from_slice(bytes);
    tag(&mut img[s..s + BLOCK], TAG_FILE_ENTRY);
}

#[must_use]
pub fn image_with_attributes(len: u32) -> Vec<u8> {
    let mut img = image();
    let s = block(1);
    img[s + 168..s + 172].copy_from_slice(&len.to_le_bytes());
    img
}

#[must_use]
pub fn image() -> Vec<u8> {
    let mut img = vec![0u8; 700 * BLOCK];
    volume_descriptors(&mut img);
    file_set(&mut img, 1);
    let root = [
        fid(FID_PARENT | FID_DIRECTORY, "", 1),
        fid(FID_DIRECTORY, "SOURCES", 3),
        fid(0, "readme.txt", 5),
        fid(FID_DIRECTORY, "empty", 6),
        fid(FID_DELETED, "erased.txt", 5),
    ];
    extent_entry(&mut img, 1, 2, &root.concat(), true);
    let sources = [
        fid(FID_PARENT | FID_DIRECTORY, "", 1),
        fid(0, "boot.wim", 8),
    ];
    extent_entry(&mut img, 3, 4, &sources.concat(), true);
    inline_entry(&mut img, 5, b"hello");
    extent_entry(
        &mut img,
        6,
        7,
        &fid(FID_PARENT | FID_DIRECTORY, "", 1),
        true,
    );
    let s = block(8);
    img[s + 56..s + 64].copy_from_slice(&3000u64.to_le_bytes());
    img[s + 212..s + 216].copy_from_slice(&16u32.to_le_bytes());
    img[s + 216..s + 220].copy_from_slice(&2048u32.to_le_bytes());
    img[s + 220..s + 224].copy_from_slice(&20u32.to_le_bytes());
    img[s + 224..s + 228].copy_from_slice(&952u32.to_le_bytes());
    img[s + 228..s + 232].copy_from_slice(&30u32.to_le_bytes());
    tag(&mut img[s..s + BLOCK], TAG_EXTENDED_FILE_ENTRY);
    img[block(20)..block(20) + 2048].fill(0xAA);
    img[block(30)..block(30) + 952].fill(0xBB);
    img
}
