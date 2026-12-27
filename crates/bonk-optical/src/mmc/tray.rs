// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::thread;

use super::{BurnOptions, Fit, Mmc, QUERY};
use crate::error::OpticalError;
use crate::scsi::{Data, Scsi};

const CAPABILITIES: u8 = 0x2A;
const LOADING: usize = 6;
const EJECTS: u8 = 0x08;
const POP_UP: u8 = 0b010;
const LOAD_EJECT: u8 = 0x02;
const START: u8 = 0x01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reload {
    Reloaded,
    Ejected,
    Kept,
}

impl<T: Scsi> Mmc<T> {
    pub fn eject(&mut self) -> Result<bool, OpticalError> {
        if self.loading()? & EJECTS == 0 {
            return Ok(false);
        }
        self.start_stop(LOAD_EJECT)?;
        Ok(true)
    }

    pub fn next_disc(
        &mut self,
        bytes: u64,
        options: BurnOptions,
        waiting: &mut dyn FnMut(&OpticalError) -> bool,
    ) -> Result<Option<Fit>, OpticalError> {
        loop {
            match self.check(bytes, options) {
                Ok(fit) => return Ok(Some(fit)),
                Err(error) if error.awaits_another_disc() => {
                    if !waiting(&error) {
                        return Ok(None);
                    }
                    thread::sleep(self.poll);
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub fn reload(&mut self) -> Result<Reload, OpticalError> {
        let loading = self.loading()?;
        if loading & EJECTS == 0 {
            return Ok(Reload::Kept);
        }
        self.start_stop(LOAD_EJECT)?;
        if loading >> 5 == POP_UP {
            return Ok(Reload::Ejected);
        }
        if let Err(error) = self.start_stop(LOAD_EJECT | START) {
            log::warn!("the drive did not load the disc back: {error}");
            return Ok(Reload::Ejected);
        }
        self.wait_ready()?;
        Ok(Reload::Reloaded)
    }

    fn loading(&mut self) -> Result<u8, OpticalError> {
        let mut reply = [0u8; 8 + 257];
        let page = self.mode_page(CAPABILITIES, &mut reply)?;
        reply[page]
            .get(LOADING)
            .copied()
            .ok_or(OpticalError::Reply("MODE SENSE"))
    }

    fn start_stop(&mut self, flags: u8) -> Result<(), OpticalError> {
        let cdb = [0x1B, 0, 0, 0, flags, 0];
        self.run("START STOP UNIT", &cdb, Data::None, QUERY)?;
        Ok(())
    }
}
