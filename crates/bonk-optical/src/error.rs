use std::error::Error;
use std::fmt;
use std::io;

use bonk_hal::{EnumerateError, Lang, format_size};

use crate::disc::KINDS;
use crate::scsi::ScsiError;

#[derive(Debug)]
pub enum OpticalError {
    Unsupported,
    Enumerate(EnumerateError),
    Open {
        path: String,
        source: io::Error,
    },
    Busy(String),
    Command {
        command: &'static str,
        error: ScsiError,
    },
    Reply(&'static str),
    NoDisc,
    Profile(u16),
    NotBlank,
    NeedsErase,
    TestProfile(u16),
    TestErase,
    TestIgnored,
    NoSpeed,
    TooSmall {
        needed: u64,
        available: u64,
    },
    Image(io::Error),
}

impl OpticalError {
    #[must_use]
    pub const fn awaits_another_disc(&self) -> bool {
        matches!(
            self,
            Self::NoDisc
                | Self::Profile(_)
                | Self::NotBlank
                | Self::NeedsErase
                | Self::TestProfile(_)
                | Self::TooSmall { .. }
        )
    }
}

impl fmt::Display for OpticalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => f.write_str("optical drives are not read on this system"),
            Self::Enumerate(e) => write!(f, "optical drives could not be listed: {e}"),
            Self::Open { path, source } => write!(f, "{path} could not be opened: {source}"),
            Self::Busy(path) => write!(
                f,
                "{path} is in use: unmount its disc or close the program using it"
            ),
            Self::Command { command, error } => write!(f, "{command} failed: {error}"),
            Self::Reply(command) => write!(f, "the drive gave no usable answer to {command}"),
            Self::NoDisc => f.write_str("the drive holds no disc"),
            Self::Profile(profile) => match KINDS.iter().find(|kind| kind.mmc == *profile) {
                Some(kind) => write!(f, "a {} disc cannot be burned", kind.label),
                None => write!(
                    f,
                    "this kind of disc (profile {profile:04x}h) cannot be burned"
                ),
            },
            Self::NotBlank => f.write_str("the disc is already written"),
            Self::NeedsErase => f.write_str("the rewritable disc already holds data"),
            Self::TestProfile(profile) => {
                match KINDS.iter().find(|kind| kind.mmc == *profile) {
                    Some(kind) => write!(f, "a {} disc", kind.label),
                    None => write!(f, "this kind of disc (profile {profile:04x}h)"),
                }?;
                write!(
                    f,
                    " cannot be burned in test mode: a test burn takes a blank {}",
                    tested_labels()
                )
            }
            Self::TestErase => f.write_str("a test burn writes nothing, so it erases nothing"),
            Self::TestIgnored => {
                f.write_str("the drive drops the Test Write bit: it cannot burn in test mode")
            }
            Self::NoSpeed => f.write_str("a burn speed is a multiple of 1x, from 1"),
            Self::TooSmall { needed, available } => write!(
                f,
                "the image takes {} and the disc holds {}",
                format_size(*needed, Lang::En),
                format_size(*available, Lang::En)
            ),
            Self::Image(e) => write!(f, "the image could not be read: {e}"),
        }
    }
}

fn tested_labels() -> String {
    let labels: Vec<&str> = KINDS
        .iter()
        .filter(|kind| kind.tested())
        .map(|kind| kind.label)
        .collect();
    match labels.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => labels.concat(),
    }
}

impl Error for OpticalError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Enumerate(e) => Some(e),
            Self::Open { source, .. } | Self::Image(source) => Some(source),
            Self::Command { error, .. } => Some(error),
            _ => None,
        }
    }
}
