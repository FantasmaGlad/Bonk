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
}

pub const NOT_READY: u8 = 0x02;
pub const UNIT_ATTENTION: u8 = 0x06;

impl Sense {
    #[must_use]
    pub fn parse(raw: &[u8]) -> Option<Self> {
        match raw.first().map(|code| code & 0x7F) {
            Some(0x70 | 0x71) if raw.len() >= 14 => Some(Self {
                key: raw[2] & 0x0F,
                code: raw[12],
                qualifier: raw[13],
            }),
            Some(0x72 | 0x73) if raw.len() >= 4 => Some(Self {
                key: raw[1] & 0x0F,
                code: raw[2],
                qualifier: raw[3],
            }),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is(&self, key: u8, code: u8) -> bool {
        self.key == key && self.code == code
    }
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
