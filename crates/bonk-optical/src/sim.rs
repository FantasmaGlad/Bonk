use std::time::Duration;

use crate::mmc::{BLOCK, be32};
use crate::scsi::{Data, Scsi, ScsiError, Sense};

const EMPTY: u8 = 0;
const INCOMPLETE: u8 = 1;
pub(crate) const COMPLETE: u8 = 2;
const OVERWRITABLE: u8 = 3;

pub struct Sim {
    pub(crate) profile: u16,
    pub(crate) status: u8,
    pub(crate) erasable: bool,
    pub(crate) background: u8,
    pub(crate) capacity: u32,
    pub(crate) data: Vec<u8>,
    pub(crate) page: Vec<u8>,
    pub(crate) reserved: Option<u32>,
    pub(crate) closes: Vec<u8>,
    pub(crate) log: Vec<u8>,
    pub(crate) full_buffer: u32,
    pub(crate) locked: bool,
    pub(crate) corrupt: bool,
}

impl Sim {
    #[must_use]
    pub fn blank(profile: u16, capacity: u32) -> Self {
        let mut page = vec![0u8; 52];
        page[0] = 0x05;
        page[1] = 0x32;
        page[15] = 0x96;
        Self {
            profile,
            status: if sequential(profile) {
                EMPTY
            } else {
                OVERWRITABLE
            },
            erasable: matches!(profile, 0x0A | 0x14 | 0x1A | 0x13 | 0x12 | 0x43),
            background: 3,
            capacity,
            data: Vec::new(),
            page,
            reserved: None,
            closes: Vec::new(),
            log: Vec::new(),
            full_buffer: 0,
            locked: false,
            corrupt: false,
        }
    }

    pub(crate) fn written(mut self, status: u8) -> Self {
        self.status = status;
        self
    }

    #[must_use]
    pub fn closed(self) -> Self {
        self.written(COMPLETE)
    }

    #[must_use]
    pub fn corrupting_reads(mut self) -> Self {
        self.corrupt = true;
        self
    }

    fn written_blocks(&self) -> u32 {
        u32::try_from(self.data.len() / BLOCK).unwrap_or(u32::MAX)
    }

    fn configuration(&self) -> Vec<u8> {
        let mut reply = vec![0u8; 8];
        reply[3] = 4;
        reply[6..8].copy_from_slice(&self.profile.to_be_bytes());
        reply
    }

    fn disc_info(&self) -> Vec<u8> {
        let mut reply = vec![0u8; 34];
        reply[1] = 32;
        reply[2] = (u8::from(self.erasable) << 4) | self.status;
        reply[3] = 1;
        reply[4] = 1;
        reply[5] = 1;
        reply[6] = 1;
        reply[7] = self.background;
        reply
    }

    fn track_info(&self) -> Vec<u8> {
        let mut reply = vec![0u8; 36];
        reply[1] = 34;
        reply[2] = 1;
        reply[3] = 1;
        reply[7] = u8::from(matches!(self.status, EMPTY | INCOMPLETE));
        reply[12..16].copy_from_slice(&self.written_blocks().to_be_bytes());
        let free = self.capacity.saturating_sub(self.written_blocks());
        reply[16..20].copy_from_slice(&free.to_be_bytes());
        reply
    }

    fn format_capacities(&self) -> Vec<u8> {
        let mut reply = vec![0, 0, 0, 8];
        reply.extend_from_slice(&self.capacity.to_be_bytes());
        reply.extend_from_slice(&[if self.background == 3 { 2 } else { 1 }, 0, 0x08, 0]);
        reply
    }

    fn mode_sense(&self) -> Vec<u8> {
        let mut reply = vec![0u8; 8];
        reply[1] = u8::try_from(6 + self.page.len()).unwrap_or(u8::MAX);
        reply.extend_from_slice(&self.page);
        reply[8] |= 0x80;
        reply
    }

    fn mode_select(&mut self, cdb: &[u8], list: &[u8]) -> Result<usize, ScsiError> {
        if cdb[1] & 0x10 == 0 || list.len() < 10 || list[8] != 0x05 || list[0..2] != [0, 0] {
            return Err(check(0x05, 0x26, 0));
        }
        self.page = list[8..].to_vec();
        Ok(list.len())
    }

    fn refuses_write(&self, lba: u32, count: u32) -> Option<ScsiError> {
        let write_type = self.page[2] & 0x0F;
        let sequence_error = match self.profile {
            0x09 | 0x0A => write_type != 1,
            0x11 | 0x14 | 0x15 => write_type != 2 || self.reserved.is_none(),
            0x1A => self.background < 2,
            _ => false,
        };
        if sequence_error {
            Some(check(0x05, 0x2C, 0))
        } else if sequential(self.profile)
            && (self.status > INCOMPLETE || lba != self.written_blocks())
        {
            Some(check(0x05, 0x21, 0x02))
        } else if lba.saturating_add(count) > self.capacity {
            Some(check(0x05, 0x21, 0))
        } else {
            None
        }
    }

    fn write(&mut self, cdb: &[u8], buf: &[u8]) -> Result<usize, ScsiError> {
        let (lba, count) = (
            be32(&cdb[2..6]),
            u32::from(u16::from_be_bytes([cdb[7], cdb[8]])),
        );
        if buf.len() != count as usize * BLOCK {
            return Err(check(0x05, 0x24, 0));
        }
        if self.full_buffer > 0 {
            self.full_buffer -= 1;
            return Err(check(0x02, 0x04, 0x08));
        }
        if let Some(error) = self.refuses_write(lba, count) {
            return Err(error);
        }
        let start = lba as usize * BLOCK;
        if self.data.len() < start + buf.len() {
            self.data.resize(start + buf.len(), 0);
        }
        self.data[start..start + buf.len()].copy_from_slice(buf);
        if sequential(self.profile) {
            self.status = INCOMPLETE;
        }
        Ok(buf.len())
    }

    fn read(&self, cdb: &[u8], buf: &mut [u8]) -> Result<usize, ScsiError> {
        let start = be32(&cdb[2..6]) as usize * BLOCK;
        for (i, byte) in buf.iter_mut().enumerate() {
            *byte = self.data.get(start + i).copied().unwrap_or(0);
        }
        if let Some(first) = buf.first_mut().filter(|_| self.corrupt) {
            *first ^= 1;
        }
        Ok(buf.len())
    }

    fn synchronize(&mut self) {
        if self
            .reserved
            .is_some_and(|blocks| blocks == self.written_blocks())
        {
            self.status = COMPLETE;
        }
    }

    fn close(&mut self, function: u8) {
        self.closes.push(function);
        match function {
            0b010 if self.profile == 0x1A => self.background = 3,
            0b010 | 0b101 | 0b110 if sequential(self.profile) => self.status = COMPLETE,
            _ => {}
        }
    }
}

impl Scsi for Sim {
    fn execute(
        &mut self,
        cdb: &[u8],
        data: Data<'_>,
        _timeout: Duration,
    ) -> Result<usize, ScsiError> {
        self.log.push(cdb[0]);
        if self.profile == 0 {
            return Err(check(0x02, 0x3A, 0));
        }
        match (cdb[0], data) {
            (0x00 | 0x35, Data::None) => {
                if cdb[0] == 0x35 {
                    self.synchronize();
                }
                Ok(0)
            }
            (0x46, Data::In(buf)) => Ok(reply(buf, &self.configuration())),
            (0x51, Data::In(buf)) => Ok(reply(buf, &self.disc_info())),
            (0x52, Data::In(buf)) => Ok(reply(buf, &self.track_info())),
            (0x23, Data::In(buf)) => Ok(reply(buf, &self.format_capacities())),
            (0x5A, Data::In(buf)) => Ok(reply(buf, &self.mode_sense())),
            (0x55, Data::Out(list)) => self.mode_select(cdb, list),
            (0x53, Data::None) => {
                self.reserved = Some(be32(&cdb[5..9]));
                Ok(0)
            }
            (0x1E, Data::None) => {
                self.locked = cdb[4] & 1 != 0;
                Ok(0)
            }
            (0x2A, Data::Out(buf)) => self.write(cdb, buf),
            (0x28, Data::In(buf)) => self.read(cdb, buf),
            (0x04, Data::Out(list)) if list.get(8) == Some(&(0x26 << 2)) => {
                self.background = 2;
                Ok(list.len())
            }
            (0x5B, Data::None) => {
                self.close(cdb[2] & 0x07);
                Ok(0)
            }
            _ => Err(check(0x05, 0x20, 0)),
        }
    }
}

fn sequential(profile: u16) -> bool {
    matches!(
        profile,
        0x09 | 0x0A | 0x11 | 0x14 | 0x15 | 0x1B | 0x2B | 0x41
    )
}

fn reply(buf: &mut [u8], answer: &[u8]) -> usize {
    let n = buf.len().min(answer.len());
    buf[..n].copy_from_slice(&answer[..n]);
    n
}

fn check(key: u8, code: u8, qualifier: u8) -> ScsiError {
    ScsiError::Check(Some(Sense {
        key,
        code,
        qualifier,
    }))
}
