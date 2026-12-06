use crate::bytes::{put_u32, put_u64};

use super::{GPT_HEADER_MIN, GPT_SIGNATURE, crc32};

/// The fields a writer chooses; the header CRC is computed from them.
pub(crate) struct GptHeaderFields {
    pub revision: u32,
    pub my_lba: u64,
    pub alternate_lba: u64,
    pub first_usable: u64,
    pub last_usable: u64,
    pub guid: [u8; 16],
    pub entries_lba: u64,
    pub entry_count: u32,
    pub entry_size: u32,
    pub table_crc: u32,
}

// UEFI specification, section 5.3.2: a 92-byte header at the start of its block, the rest zero.
pub(crate) fn gpt_header_bytes(block: usize, fields: &GptHeaderFields) -> Vec<u8> {
    let mut header = vec![0u8; block];
    header[..8].copy_from_slice(GPT_SIGNATURE);
    put_u32(&mut header, 8, fields.revision);
    put_u32(&mut header, 12, GPT_HEADER_MIN as u32);
    put_u64(&mut header, 24, fields.my_lba);
    put_u64(&mut header, 32, fields.alternate_lba);
    put_u64(&mut header, 40, fields.first_usable);
    put_u64(&mut header, 48, fields.last_usable);
    header[56..72].copy_from_slice(&fields.guid);
    put_u64(&mut header, 72, fields.entries_lba);
    put_u32(&mut header, 80, fields.entry_count);
    put_u32(&mut header, 84, fields.entry_size);
    put_u32(&mut header, 88, fields.table_crc);
    let crc = crc32(&header[..GPT_HEADER_MIN]);
    put_u32(&mut header, 16, crc);
    header
}
