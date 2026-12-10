use super::{Mmc, QUERY};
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
    pub fn reload(&mut self) -> Result<Reload, OpticalError> {
        let mut reply = [0u8; 8 + 257];
        let page = self.mode_page(CAPABILITIES, &mut reply)?;
        let loading = reply[page]
            .get(LOADING)
            .copied()
            .ok_or(OpticalError::Reply("MODE SENSE"))?;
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

    fn start_stop(&mut self, flags: u8) -> Result<(), OpticalError> {
        let cdb = [0x1B, 0, 0, 0, flags, 0];
        self.run("START STOP UNIT", &cdb, Data::None, QUERY)?;
        Ok(())
    }
}
