// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod burn;
#[cfg(test)]
mod copies_tests;
mod erase;
mod info;
mod method;
mod speed;
#[cfg(test)]
mod speed_tests;
#[cfg(test)]
mod tests;
mod tray;
#[cfg(test)]
mod trial_tests;

use std::ops::Range;
use std::thread;
use std::time::{Duration, Instant};

pub use burn::{BurnOptions, Burned, Fit, OptionRefusal, Phase};
pub(crate) use info::be32;
pub use info::{DiscInfo, Status, TrackInfo};
use info::{PROFILE_LIST, profile_list};
use method::Method;
pub use tray::Reload;

use crate::error::OpticalError;
use crate::scsi::{Data, NOT_READY, Scsi, UNIT_ATTENTION};

pub const BLOCK: usize = 2048;
const QUERY: Duration = Duration::from_secs(30);
const TRANSFER: Duration = Duration::from_secs(120);
const BUSY_LIMIT: Duration = Duration::from_secs(60 * 60);
const UNIT_ATTENTIONS: u32 = 8;
const ASC_NOT_READY: u8 = 0x04;
const ASC_NO_MEDIUM: u8 = 0x3A;
const MEDIUM_ERROR: u8 = 0x03;
const RUN_OUT_BLOCKS: u32 = 2;

pub struct Mmc<T> {
    scsi: T,
    poll: Duration,
}

impl<T: Scsi> Mmc<T> {
    pub fn new(scsi: T) -> Self {
        Self {
            scsi,
            poll: Duration::from_secs(1),
        }
    }

    fn run(
        &mut self,
        command: &'static str,
        cdb: &[u8],
        data: Data<'_>,
        timeout: Duration,
    ) -> Result<usize, OpticalError> {
        self.scsi
            .execute(cdb, data, timeout)
            .map_err(|error| OpticalError::Command { command, error })
    }

    pub fn wait_ready(&mut self) -> Result<(), OpticalError> {
        self.wait(&mut |_| {})
    }

    fn wait(&mut self, report: &mut dyn FnMut(Option<u16>)) -> Result<(), OpticalError> {
        let deadline = Instant::now() + BUSY_LIMIT;
        let mut attentions = 0;
        loop {
            let error = match self.scsi.execute(&[0x00; 6], Data::None, QUERY) {
                Ok(_) => return Ok(()),
                Err(error) => error,
            };
            match error.sense() {
                Some(s) if s.is(NOT_READY, ASC_NO_MEDIUM) => return Err(OpticalError::NoDisc),
                Some(s) if s.is(NOT_READY, ASC_NOT_READY) && Instant::now() < deadline => {
                    report(s.progress);
                    thread::sleep(self.poll);
                }
                Some(s) if s.key == UNIT_ATTENTION && attentions < UNIT_ATTENTIONS => {
                    attentions += 1
                }
                _ => {
                    return Err(OpticalError::Command {
                        command: "TEST UNIT READY",
                        error,
                    });
                }
            }
        }
    }

    pub fn current_profile(&mut self) -> Result<u16, OpticalError> {
        let mut reply = [0u8; 8];
        let cdb = [0x46, 0x01, 0, 0, 0, 0, 0, 0, 8, 0];
        let done = self.run("GET CONFIGURATION", &cdb, Data::In(&mut reply), QUERY)?;
        short(done, 8, "GET CONFIGURATION")?;
        Ok(u16::from_be_bytes([reply[6], reply[7]]))
    }

    pub fn profiles(&mut self) -> Result<Vec<u16>, OpticalError> {
        let mut reply = [0u8; PROFILE_LIST];
        let [high, low] = u16::try_from(PROFILE_LIST)
            .unwrap_or(u16::MAX)
            .to_be_bytes();
        let cdb = [0x46, 0x02, 0, 0, 0, 0, 0, high, low, 0];
        let done = self.run("GET CONFIGURATION", &cdb, Data::In(&mut reply), QUERY)?;
        profile_list(&reply[..done]).ok_or(OpticalError::Reply("GET CONFIGURATION"))
    }

    pub fn disc_information(&mut self) -> Result<DiscInfo, OpticalError> {
        let mut reply = [0u8; 34];
        let cdb = [0x51, 0, 0, 0, 0, 0, 0, 0, 34, 0];
        let done = self.run("READ DISC INFORMATION", &cdb, Data::In(&mut reply), QUERY)?;
        DiscInfo::parse(&reply[..done]).ok_or(OpticalError::Reply("READ DISC INFORMATION"))
    }

    pub fn track_information(&mut self, track: u16) -> Result<TrackInfo, OpticalError> {
        let mut reply = [0u8; 36];
        let [high, low] = track.to_be_bytes();
        let cdb = [0x52, 0x01, 0, 0, high, low, 0, 0, 36, 0];
        let done = self.run("READ TRACK INFORMATION", &cdb, Data::In(&mut reply), QUERY)?;
        TrackInfo::parse(&reply[..done]).ok_or(OpticalError::Reply("READ TRACK INFORMATION"))
    }

    fn format_capacity(&mut self) -> Result<u32, OpticalError> {
        let mut reply = [0u8; 12];
        let cdb = [0x23, 0, 0, 0, 0, 0, 0, 0, 12, 0];
        let done = self.run("READ FORMAT CAPACITIES", &cdb, Data::In(&mut reply), QUERY)?;
        short(done, 12, "READ FORMAT CAPACITIES")?;
        Ok(be32(&reply[4..8]))
    }

    pub fn readable_blocks(&mut self) -> Result<u32, OpticalError> {
        let recorded = self.recorded_blocks()?;
        if recorded <= RUN_OUT_BLOCKS || !matches!(self.current_profile()?, 0x08..=0x0A) {
            return Ok(recorded);
        }
        let mut tail = vec![0u8; RUN_OUT_BLOCKS as usize * BLOCK];
        match self.read(recorded - RUN_OUT_BLOCKS, &mut tail) {
            Err(OpticalError::Command { error, .. })
                if error.sense().is_some_and(|sense| sense.key == MEDIUM_ERROR) =>
            {
                Ok(recorded - RUN_OUT_BLOCKS)
            }
            other => other.map(|()| recorded),
        }
    }

    fn recorded_blocks(&mut self) -> Result<u32, OpticalError> {
        let mut reply = [0u8; 8];
        let cdb = [0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let done = self.run("READ CAPACITY", &cdb, Data::In(&mut reply), QUERY)?;
        short(done, 8, "READ CAPACITY")?;
        if usize::try_from(be32(&reply[4..8])) != Ok(BLOCK) {
            return Err(OpticalError::Reply("READ CAPACITY"));
        }
        Ok(be32(&reply[..4]).saturating_add(1))
    }

    fn room(&mut self, method: Method, disc: &DiscInfo) -> Result<u32, OpticalError> {
        if method.in_place() {
            self.format_capacity()
        } else if disc.status == Status::Empty {
            Ok(self.track_information(disc.last_track)?.free_blocks)
        } else {
            Ok(0)
        }
    }

    fn mode_page(&mut self, code: u8, reply: &mut [u8]) -> Result<Range<usize>, OpticalError> {
        let [high, low] = u16::try_from(reply.len()).unwrap_or(u16::MAX).to_be_bytes();
        let cdb = [0x5A, 0x08, code, 0, 0, 0, 0, high, low, 0];
        let done = self.run("MODE SENSE", &cdb, Data::In(reply), QUERY)?;
        let start = 8 + usize::from(u16::from_be_bytes([reply[6], reply[7]]));
        let end = reply
            .get(start + 1)
            .map_or(usize::MAX, |length| start + usize::from(*length) + 2);
        if end > done.min(reply.len()) || reply[start] & 0x3F != code {
            return Err(OpticalError::Reply("MODE SENSE"));
        }
        Ok(start..end)
    }

    fn write_parameters(&mut self, set: impl FnOnce(&mut [u8])) -> Result<(), OpticalError> {
        let mut reply = [0u8; 8 + 60];
        let page = self.mode_page(0x05, &mut reply)?;
        if page.len() < 16 {
            return Err(OpticalError::Reply("MODE SENSE"));
        }
        let mut list = vec![0u8; 8 + page.len()];
        list[8..].copy_from_slice(&reply[page]);
        list[8] &= 0x3F;
        set(&mut list[8..]);
        let [high, low] = u16::try_from(list.len()).unwrap_or(u16::MAX).to_be_bytes();
        let select = [0x55, 0x10, 0, 0, 0, 0, 0, high, low, 0];
        self.run("MODE SELECT", &select, Data::Out(&list), QUERY)?;
        Ok(())
    }

    fn reserve_track(&mut self, blocks: u32) -> Result<(), OpticalError> {
        let [a, b, c, d] = blocks.to_be_bytes();
        let cdb = [0x53, 0, 0, 0, 0, a, b, c, d, 0];
        self.run("RESERVE TRACK", &cdb, Data::None, QUERY)?;
        Ok(())
    }

    fn write(&mut self, lba: u32, data: &[u8]) -> Result<(), OpticalError> {
        let cdb = transfer_cdb(0x2A, lba, data.len());
        let deadline = Instant::now() + BUSY_LIMIT;
        loop {
            match self.scsi.execute(&cdb, Data::Out(data), TRANSFER) {
                Ok(_) => return Ok(()),
                Err(error) => match error.sense() {
                    Some(s) if s.is(NOT_READY, ASC_NOT_READY) && Instant::now() < deadline => {
                        thread::sleep(self.poll / 10);
                    }
                    _ => {
                        return Err(OpticalError::Command {
                            command: "WRITE(10)",
                            error,
                        });
                    }
                },
            }
        }
    }

    pub fn read(&mut self, lba: u32, buf: &mut [u8]) -> Result<(), OpticalError> {
        let cdb = transfer_cdb(0x28, lba, buf.len());
        let wanted = buf.len();
        let done = self.run("READ(10)", &cdb, Data::In(buf), TRANSFER)?;
        short(done, wanted, "READ(10)")
    }

    fn synchronize_cache(
        &mut self,
        report: &mut dyn FnMut(Option<u16>),
    ) -> Result<(), OpticalError> {
        self.run(
            "SYNCHRONIZE CACHE",
            &[0x35, 0x02, 0, 0, 0, 0, 0, 0, 0, 0],
            Data::None,
            QUERY,
        )?;
        self.wait(report)
    }

    fn close(
        &mut self,
        function: u8,
        track: u16,
        report: &mut dyn FnMut(Option<u16>),
    ) -> Result<(), OpticalError> {
        let [high, low] = track.to_be_bytes();
        let cdb = [0x5B, 0x01, function, 0, high, low, 0, 0, 0, 0];
        self.run("CLOSE TRACK/SESSION", &cdb, Data::None, QUERY)?;
        self.wait(report)
    }

    fn format_plus_rw(&mut self) -> Result<(), OpticalError> {
        let list = [0, 0x02, 0, 8, 0xFF, 0xFF, 0xFF, 0xFF, 0x26 << 2, 0, 0, 0];
        self.run(
            "FORMAT UNIT",
            &[0x04, 0x11, 0, 0, 0, 0],
            Data::Out(&list),
            QUERY,
        )?;
        self.wait_ready()
    }

    fn lock(&mut self, prevent: bool) -> Result<(), OpticalError> {
        let cdb = [0x1E, 0, 0, 0, u8::from(prevent), 0];
        self.run("PREVENT ALLOW MEDIUM REMOVAL", &cdb, Data::None, QUERY)?;
        Ok(())
    }
}

fn transfer_cdb(opcode: u8, lba: u32, bytes: usize) -> [u8; 10] {
    let [a, b, c, d] = lba.to_be_bytes();
    let [high, low] = u16::try_from(bytes / BLOCK)
        .unwrap_or(u16::MAX)
        .to_be_bytes();
    [opcode, 0, a, b, c, d, 0, high, low, 0]
}

fn short(done: usize, wanted: usize, command: &'static str) -> Result<(), OpticalError> {
    if done < wanted {
        Err(OpticalError::Reply(command))
    } else {
        Ok(())
    }
}
