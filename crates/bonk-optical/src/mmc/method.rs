// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::info::{DiscInfo, Status};
use crate::disc::KINDS;
use crate::error::OpticalError;

pub(crate) const CLOSE_TRACK: u8 = 0b001;
pub(crate) const CLOSE_SESSION: u8 = 0b010;
const FINALIZE_MINIMAL_RADIUS: u8 = 0b101;
const FINALIZE_DISC: u8 = 0b110;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    TrackAtOnce,
    DiscAtOnce,
    Sequential { finalize: u8 },
    PlusRw,
    RestrictedOverwrite,
    InPlace,
}

impl Method {
    pub(crate) fn of(profile: u16) -> Result<Self, OpticalError> {
        match profile {
            0x09 | 0x0A => Ok(Self::TrackAtOnce),
            0x11 | 0x14 | 0x15 => Ok(Self::DiscAtOnce),
            0x1B | 0x2B => Ok(Self::Sequential {
                finalize: FINALIZE_MINIMAL_RADIUS,
            }),
            0x41 => Ok(Self::Sequential {
                finalize: FINALIZE_DISC,
            }),
            0x1A => Ok(Self::PlusRw),
            0x13 => Ok(Self::RestrictedOverwrite),
            0x12 | 0x43 => Ok(Self::InPlace),
            other => Err(OpticalError::Profile(other)),
        }
    }

    pub(crate) const fn in_place(self) -> bool {
        matches!(
            self,
            Self::PlusRw | Self::RestrictedOverwrite | Self::InPlace
        )
    }

    pub(crate) fn tested(profile: u16, disc: &DiscInfo) -> Result<(), OpticalError> {
        if !KINDS
            .iter()
            .any(|kind| kind.mmc == profile && kind.tested())
        {
            Err(OpticalError::TestProfile(profile))
        } else if disc.status == Status::Empty {
            Ok(())
        } else {
            Err(OpticalError::NotBlank)
        }
    }

    pub(crate) fn erases(self, disc: &DiscInfo, erase: bool) -> Result<bool, OpticalError> {
        if self.in_place() || disc.status == Status::Empty {
            Ok(false)
        } else if !disc.erasable {
            Err(OpticalError::NotBlank)
        } else if erase {
            Ok(true)
        } else {
            Err(OpticalError::NeedsErase)
        }
    }
}
