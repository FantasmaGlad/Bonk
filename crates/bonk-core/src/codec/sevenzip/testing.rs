// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::MAGIC;
use super::header::HEADER;
use crate::partition::crc32;

const END: u8 = 0x00;
const FILES: u8 = 0x05;
const EMPTY_STREAM: u8 = 0x0E;
const NAME: u8 = 0x11;
const MAIN_STREAMS: u8 = 0x04;
const UNPACK_INFO: u8 = 0x07;
const SUBSTREAMS: u8 = 0x08;

pub const EMPTY_FILE: [u8; 3] = [0x0F, 1, 0x80];
const NO_EMPTY_FILE: [u8; 2] = [0x0F, 0];
pub const DUMMY: [u8; 4] = [0x19, 2, 0, 0];
const SUBSTREAMS_CRC: [u8; 2] = [0x0A, 1];

pub fn archive(header: &[u8]) -> Vec<u8> {
    let mut start = Vec::new();
    start.extend(0u64.to_le_bytes());
    start.extend((header.len() as u64).to_le_bytes());
    start.extend(crc32(header).to_le_bytes());
    let mut archive = MAGIC.to_vec();
    archive.extend([0, 4]);
    archive.extend(crc32(&start).to_le_bytes());
    archive.extend(start);
    archive.extend(header);
    archive
}

fn number(value: u64) -> Vec<u8> {
    let mut bytes = vec![0xFF];
    bytes.extend(value.to_le_bytes());
    bytes
}

pub fn empty_image(properties: &[u8]) -> Vec<u8> {
    let mut header = vec![HEADER, FILES, 1, EMPTY_STREAM, 1, 0x80];
    header.extend(properties);
    header.extend([NAME, 13, 0]);
    header.extend("a.img".encode_utf16().flat_map(u16::to_le_bytes));
    header.extend([0, 0, END, END]);
    archive(&header)
}

pub fn repeated_empty_files(files: u64, times: usize) -> Vec<u8> {
    let mut header = vec![HEADER, FILES];
    header.extend(number(files));
    header.extend(NO_EMPTY_FILE.repeat(times));
    archive(&header)
}

pub fn repeated_checksums(files: usize, times: usize) -> Vec<u8> {
    let mut header = vec![HEADER, MAIN_STREAMS, UNPACK_INFO];
    header.extend([0x0B, 1, 0, 1, 0x01, 0x00, 0x0C]);
    header.extend(number(files as u64));
    header.extend([END, SUBSTREAMS, 0x0D]);
    header.extend(number(files as u64));
    header.push(0x09);
    header.extend(vec![1; files - 1]);
    header.extend(SUBSTREAMS_CRC);
    header.extend(vec![0; files * 4]);
    header.extend(SUBSTREAMS_CRC.repeat(times - 1));
    header.extend([END, END, END]);
    archive(&header)
}
