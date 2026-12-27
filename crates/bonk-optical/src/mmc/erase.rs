// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::method::Method;
use super::{Mmc, QUERY, be32, short};
use crate::error::OpticalError;
use crate::scsi::{Data, Scsi};

const IMMED: u8 = 1 << 4;
const BLANK_MINIMAL: u8 = 0b001;
const ATIP: u8 = 0b0100;
const MSF: u8 = 1 << 1;
const LEAD_IN_FRAMES: u32 = 150;
const FORMAT_REPLY: usize = 4 + 8 * 32;

impl<T: Scsi> Mmc<T> {
    pub(super) fn blank(
        &mut self,
        report: &mut dyn FnMut(Option<u16>),
    ) -> Result<(), OpticalError> {
        let cdb = [0xA1, IMMED | BLANK_MINIMAL, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        self.run("BLANK", &cdb, Data::None, QUERY)?;
        self.wait(report)
    }

    pub(super) fn erased_room(&mut self, method: Method) -> Result<u32, OpticalError> {
        if method == Method::TrackAtOnce {
            self.last_lead_out()
        } else {
            self.formattable_blocks()
        }
    }

    fn last_lead_out(&mut self) -> Result<u32, OpticalError> {
        let mut reply = [0u8; 28];
        let cdb = [0x43, MSF, ATIP, 0, 0, 0, 0, 0, 28, 0];
        let done = self.run("READ ATIP", &cdb, Data::In(&mut reply), QUERY)?;
        short(done, 15, "READ ATIP")?;
        lead_out_block(reply[12], reply[13], reply[14]).ok_or(OpticalError::Reply("READ ATIP"))
    }

    fn formattable_blocks(&mut self) -> Result<u32, OpticalError> {
        let mut reply = [0u8; FORMAT_REPLY];
        let [high, low] = u16::try_from(FORMAT_REPLY)
            .unwrap_or(u16::MAX)
            .to_be_bytes();
        let cdb = [0x23, 0, 0, 0, 0, 0, 0, high, low, 0];
        let done = self.run("READ FORMAT CAPACITIES", &cdb, Data::In(&mut reply), QUERY)?;
        let end = done.min(4 + usize::from(reply[3]));
        reply
            .get(12..end)
            .into_iter()
            .flat_map(|formats| formats.as_chunks::<8>().0)
            .filter(|format| matches!(format[4] >> 2, 0x00 | 0x10))
            .map(|format| be32(&format[..4]))
            .max()
            .ok_or(OpticalError::Reply("READ FORMAT CAPACITIES"))
    }
}

fn lead_out_block(minute: u8, second: u8, frame: u8) -> Option<u32> {
    if second >= 60 || frame >= 75 {
        return None;
    }
    ((u32::from(minute) * 60 + u32::from(second)) * 75 + u32::from(frame))
        .checked_sub(LEAD_IN_FRAMES)
}
