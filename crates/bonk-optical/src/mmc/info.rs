// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Empty,
    Incomplete,
    Complete,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscInfo {
    pub status: Status,
    pub erasable: bool,
    pub last_track: u16,
    pub background: u8,
}

impl DiscInfo {
    pub(crate) fn parse(raw: &[u8]) -> Option<Self> {
        (raw.len() >= 12).then(|| Self {
            status: match raw[2] & 0x03 {
                0 => Status::Empty,
                1 => Status::Incomplete,
                2 => Status::Complete,
                _ => Status::Other,
            },
            erasable: raw[2] & 0x10 != 0,
            last_track: u16::from_be_bytes([raw[11], raw[6]]),
            background: raw[7] & 0x03,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackInfo {
    pub number: u16,
    pub next_writable: Option<u32>,
    pub free_blocks: u32,
}

impl TrackInfo {
    pub(crate) fn parse(raw: &[u8]) -> Option<Self> {
        (raw.len() >= 20).then(|| Self {
            number: u16::from_be_bytes([raw.get(32).copied().unwrap_or(0), raw[2]]),
            next_writable: (raw[7] & 0x01 != 0).then(|| be32(&raw[12..16])),
            free_blocks: be32(&raw[16..20]),
        })
    }
}

pub(crate) const PROFILE_LIST: usize = 8 + 4 + 255;

pub(crate) fn profile_list(raw: &[u8]) -> Option<Vec<u16>> {
    let feature = raw.get(8..12)?;
    if feature[..2] != [0, 0] {
        return None;
    }
    let end = (12 + usize::from(feature[3])).min(raw.len());
    let descriptors = raw.get(12..end)?;
    Some(
        descriptors
            .as_chunks::<4>()
            .0
            .iter()
            .map(|descriptor| u16::from_be_bytes([descriptor[0], descriptor[1]]))
            .collect(),
    )
}

pub(crate) fn be32(raw: &[u8]) -> u32 {
    u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]])
}
