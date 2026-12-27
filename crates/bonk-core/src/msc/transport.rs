// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt;
use std::io;

use crate::block::BlockError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    In,
    Out,
}

#[derive(Debug)]
pub enum BulkError {
    Stall,
    Disconnected,
    Other(io::Error),
}

pub trait BulkTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), BulkError>;
    fn receive(&mut self, buf: &mut [u8]) -> Result<usize, BulkError>;
    fn clear_halt(&mut self, direction: Direction) -> Result<(), BulkError>;
    fn reset(&mut self) -> Result<(), BulkError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sense {
    pub key: u8,
    pub code: u8,
    pub qualifier: u8,
}

#[derive(Debug)]
pub enum MscError {
    Bulk(BulkError),
    Protocol(&'static str),
    Phase,
    Check(Option<Sense>),
    Short { expected: usize, done: usize },
}

impl fmt::Display for MscError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bulk(BulkError::Stall) => f.write_str("USB endpoint stalled"),
            Self::Bulk(BulkError::Disconnected) => f.write_str("USB device disconnected"),
            Self::Bulk(BulkError::Other(err)) => write!(f, "USB transfer failed: {err}"),
            Self::Protocol(what) => write!(f, "USB storage protocol error: {what}"),
            Self::Phase => f.write_str("USB storage phase error"),
            Self::Check(Some(sense)) => write!(
                f,
                "SCSI command failed: sense {:02x}/{:02x}/{:02x}",
                sense.key, sense.code, sense.qualifier
            ),
            Self::Check(None) => f.write_str("SCSI command failed"),
            Self::Short { expected, done } => {
                write!(f, "short USB transfer: {done} bytes of {expected}")
            }
        }
    }
}

impl std::error::Error for MscError {}

impl From<BulkError> for MscError {
    fn from(error: BulkError) -> Self {
        Self::Bulk(error)
    }
}

impl From<MscError> for io::Error {
    fn from(error: MscError) -> Self {
        let kind = match &error {
            MscError::Bulk(BulkError::Disconnected) => io::ErrorKind::NotConnected,
            _ => io::ErrorKind::Other,
        };
        Self::new(kind, error)
    }
}

impl From<MscError> for BlockError {
    fn from(error: MscError) -> Self {
        Self::Io(error.into())
    }
}
