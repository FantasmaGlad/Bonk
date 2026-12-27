// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt;
use std::io;
use std::time::Duration;

pub enum Data<'a> {
    None,
    In(&'a mut [u8]),
    Out(&'a [u8]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sense {
    pub key: u8,
    pub code: u8,
    pub qualifier: u8,
    pub progress: Option<u16>,
}

pub const NO_SENSE: u8 = 0x00;
pub const NOT_READY: u8 = 0x02;
pub const ILLEGAL_REQUEST: u8 = 0x05;
pub const UNIT_ATTENTION: u8 = 0x06;
const SKSV: u8 = 0x80;
const KEY_SPECIFIC_DESCRIPTOR: u8 = 0x02;

impl Sense {
    #[must_use]
    pub fn parse(raw: &[u8]) -> Option<Self> {
        let (key, code, qualifier, specific) = match raw.first().map(|code| code & 0x7F) {
            Some(0x70 | 0x71) if raw.len() >= 14 => {
                (raw[2] & 0x0F, raw[12], raw[13], raw.get(15..18))
            }
            Some(0x72 | 0x73) if raw.len() >= 4 => {
                (raw[1] & 0x0F, raw[2], raw[3], key_specific_descriptor(raw))
            }
            _ => return None,
        };
        let progress = specific
            .filter(|bytes| bytes[0] & SKSV != 0 && matches!(key, NO_SENSE | NOT_READY))
            .map(|bytes| u16::from_be_bytes([bytes[1], bytes[2]]));
        Some(Self {
            key,
            code,
            qualifier,
            progress,
        })
    }

    #[must_use]
    pub const fn is(&self, key: u8, code: u8) -> bool {
        self.key == key && self.code == code
    }
}

fn key_specific_descriptor(raw: &[u8]) -> Option<&[u8]> {
    let end = 8 + usize::from(*raw.get(7)?);
    let mut rest = raw.get(8..end.min(raw.len()))?;
    while let [kind, length, ..] = *rest {
        if kind == KEY_SPECIFIC_DESCRIPTOR {
            return rest.get(4..7);
        }
        rest = rest.get(2 + usize::from(length)..)?;
    }
    None
}

#[derive(Debug)]
pub enum ScsiError {
    Check(Option<Sense>),
    Io(io::Error),
}

impl ScsiError {
    #[must_use]
    pub fn sense(&self) -> Option<Sense> {
        match self {
            Self::Check(sense) => *sense,
            Self::Io(_) => None,
        }
    }
}

impl fmt::Display for ScsiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Check(Some(s)) => write!(
                f,
                "the drive refused it, sense {:02x}/{:02x}/{:02x}",
                s.key, s.code, s.qualifier
            ),
            Self::Check(None) => f.write_str("the drive refused it"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ScsiError {}

pub trait Scsi {
    fn execute(
        &mut self,
        cdb: &[u8],
        data: Data<'_>,
        timeout: Duration,
    ) -> Result<usize, ScsiError>;
}

impl<S: Scsi + ?Sized> Scsi for Box<S> {
    fn execute(
        &mut self,
        cdb: &[u8],
        data: Data<'_>,
        timeout: Duration,
    ) -> Result<usize, ScsiError> {
        (**self).execute(cdb, data, timeout)
    }
}
