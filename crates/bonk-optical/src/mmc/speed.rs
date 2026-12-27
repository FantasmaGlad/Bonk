// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::{Mmc, QUERY};
use crate::disc::{Family, KINDS};
use crate::error::OpticalError;
use crate::scsi::{Data, ILLEGAL_REQUEST, Scsi};

const READ_AT_MOST: u16 = 0xFFFF;
const STREAM_READ_AT_MOST: u32 = 0x1000_0000;
const ONE_SECOND_MS: u32 = 1000;
const DESCRIPTOR: usize = 28;

impl<T: Scsi> Mmc<T> {
    pub(super) fn write_speed(
        &mut self,
        profile: u16,
        multiple: u16,
        blocks: u32,
    ) -> Result<(), OpticalError> {
        let family = KINDS
            .iter()
            .find(|kind| kind.mmc == profile)
            .map(|kind| kind.family)
            .ok_or(OpticalError::Profile(profile))?;
        let speed = family.kilobytes_per_second(multiple);
        if family != Family::Cd {
            match self.set_streaming(speed, blocks) {
                Err(OpticalError::Command { error, .. })
                    if error
                        .sense()
                        .is_some_and(|sense| sense.key == ILLEGAL_REQUEST) =>
                {
                    log::info!("SET STREAMING refused ({error}), SET CD SPEED sets the speed");
                }
                other => return other,
            }
        }
        self.set_cd_speed(speed)
    }

    fn set_cd_speed(&mut self, speed: u32) -> Result<(), OpticalError> {
        let [read_high, read_low] = READ_AT_MOST.to_be_bytes();
        let [high, low] = u16::try_from(speed).unwrap_or(u16::MAX).to_be_bytes();
        let cdb = [0xBB, 0, read_high, read_low, high, low, 0, 0, 0, 0, 0, 0];
        self.run("SET CD SPEED", &cdb, Data::None, QUERY)?;
        Ok(())
    }

    fn set_streaming(&mut self, speed: u32, blocks: u32) -> Result<(), OpticalError> {
        let mut descriptor = [0u8; DESCRIPTOR];
        let fields = [
            (8, blocks.saturating_sub(1)),
            (12, STREAM_READ_AT_MOST),
            (16, ONE_SECOND_MS),
            (20, speed),
            (24, ONE_SECOND_MS),
        ];
        for (at, value) in fields {
            descriptor[at..at + 4].copy_from_slice(&value.to_be_bytes());
        }
        let cdb = [0xB6, 0, 0, 0, 0, 0, 0, 0, 0, 0, DESCRIPTOR as u8, 0];
        self.run("SET STREAMING", &cdb, Data::Out(&descriptor), QUERY)?;
        Ok(())
    }
}
