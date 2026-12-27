// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Duration;

use super::{Sim, check, reply};
use crate::mmc::be32;
use crate::scsi::{Data, Scsi, ScsiError};

impl Scsi for Sim {
    fn execute(
        &mut self,
        cdb: &[u8],
        data: Data<'_>,
        _timeout: Duration,
    ) -> Result<usize, ScsiError> {
        self.log.push(cdb[0]);
        if self.profile == 0 && !matches!(cdb[0], 0x12 | 0x46) {
            return Err(check(0x02, 0x3A, 0));
        }
        if self.refused.contains(&cdb[0]) {
            return Err(check(0x05, 0x20, 0));
        }
        match data {
            Data::None => self.command(cdb),
            Data::In(buf) => self.answer(cdb, buf),
            Data::Out(list) => self.receive(cdb, list),
        }
    }
}

impl Sim {
    fn command(&mut self, cdb: &[u8]) -> Result<usize, ScsiError> {
        match cdb[0] {
            0x00 => return self.test_unit_ready(),
            0x1B => return self.start_stop(cdb[4]),
            0xA1 => return self.erase(cdb[1]),
            0x35 => self.synchronize(),
            0x53 => self.reserved = Some(be32(&cdb[5..9])),
            0xBB => {
                let speed = u16::from_be_bytes([cdb[4], cdb[5]]);
                self.speeds.push((0xBB, u32::from(speed)));
            }
            0x1E => self.locked = cdb[4] & 1 != 0,
            0x5B => self.close(cdb[2] & 0x07),
            _ => return Err(check(0x05, 0x20, 0)),
        }
        Ok(0)
    }

    fn answer(&mut self, cdb: &[u8], buf: &mut [u8]) -> Result<usize, ScsiError> {
        let answer = match cdb[0] {
            0x28 => return self.read(cdb, buf),
            0x12 => Self::inquiry(),
            0x46 => self.configuration(cdb),
            0x51 => self.disc_info(),
            0x52 => self.track_info(),
            0x23 => self.format_capacities(),
            0x25 => self.capacity_reply(),
            0x43 if cdb[2] == 4 && matches!(self.profile, 0x09 | 0x0A) => self.atip(),
            0x5A => self.mode_sense(cdb),
            _ => return Err(check(0x05, 0x20, 0)),
        };
        Ok(reply(buf, &answer))
    }

    fn receive(&mut self, cdb: &[u8], list: &[u8]) -> Result<usize, ScsiError> {
        match cdb[0] {
            0x55 => self.mode_select(cdb, list),
            0x2A => self.write(cdb, list),
            0xB6 if list.len() == 28 => {
                self.speeds.push((0xB6, be32(&list[20..24])));
                Ok(list.len())
            }
            0x04 if list.get(8) == Some(&(0x26 << 2)) => {
                self.background = 2;
                Ok(list.len())
            }
            _ => Err(check(0x05, 0x20, 0)),
        }
    }
}
