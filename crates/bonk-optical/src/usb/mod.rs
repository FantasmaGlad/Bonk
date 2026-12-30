// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) mod termux;
#[cfg(test)]
mod tests;

use std::time::Duration;

use bonk_core::msc::{self, BulkTransport, Inquiry, MassStorage, MscError};
use bonk_hal::Bus;

use crate::disc::{Disc, DiscState, KINDS, recordable};
use crate::drive::Drive;
use crate::error::OpticalError;
use crate::mmc::{BLOCK, Mmc};
use crate::scsi::{Data, Scsi, ScsiError, Sense};

const REQUEST_SENSE: [u8; 6] = [0x03, 0, 0, 0, 18, 0];

pub struct BulkScsi<T> {
    storage: MassStorage<T>,
}

impl<T: BulkTransport> BulkScsi<T> {
    pub fn new(transport: T) -> Self {
        Self {
            storage: MassStorage::new(transport),
        }
    }

    pub fn inquiry(&mut self) -> Result<Inquiry, MscError> {
        self.storage.inquiry()
    }

    fn sense(&mut self) -> Option<Sense> {
        let mut raw = [0u8; 18];
        let done = self
            .storage
            .execute(&REQUEST_SENSE, msc::Data::In(&mut raw))
            .ok()?;
        Sense::parse(&raw[..done])
    }
}

impl<T: BulkTransport> Scsi for BulkScsi<T> {
    fn execute(
        &mut self,
        cdb: &[u8],
        data: Data<'_>,
        _timeout: Duration,
    ) -> Result<usize, ScsiError> {
        let data = match data {
            Data::None => msc::Data::None,
            Data::In(buf) => msc::Data::In(buf),
            Data::Out(buf) => msc::Data::Out(buf),
        };
        match self.storage.execute(cdb, data) {
            Ok(done) => Ok(done),
            Err(MscError::Check(_)) => Err(ScsiError::Check(self.sense())),
            Err(error) => Err(ScsiError::Io(error.into())),
        }
    }
}

pub fn usb_drive<T: BulkTransport>(
    transport: T,
    id: String,
    path: String,
) -> Result<Option<Drive>, OpticalError> {
    let mut scsi = BulkScsi::new(transport);
    let Some(found) = scsi.inquiry().ok().filter(Inquiry::is_optical) else {
        return Ok(None);
    };
    let model = format!("{} {}", found.vendor, found.product)
        .trim()
        .to_owned();
    let mut mmc = Mmc::new(scsi);
    let profiles = mmc.profiles()?;
    Ok(Some(Drive {
        serial: None,
        location: None,
        id,
        path,
        model,
        bus: Bus::Usb,
        records: recordable(|kind| profiles.contains(&kind.mmc)),
        disc: inserted(&mut mmc),
        mount_points: Vec::new(),
    }))
}

fn inserted<T: Scsi>(mmc: &mut Mmc<T>) -> Option<Disc> {
    if let Err(error) = mmc.wait_ready() {
        if !matches!(error, OpticalError::NoDisc) {
            log::info!("the disc in the drive was not read: {error}");
        }
        return None;
    }
    let profile = mmc.current_profile().ok().filter(|profile| *profile != 0)?;
    let state = mmc
        .disc_information()
        .ok()
        .map(|disc| DiscState::of(disc.status));
    let size_bytes = match state {
        Some(DiscState::Blank) | None => None,
        Some(_) => mmc
            .readable_blocks()
            .ok()
            .map(|blocks| u64::from(blocks) * BLOCK as u64),
    };
    Some(Disc {
        kind: KINDS.iter().find(|kind| kind.mmc == profile),
        state,
        volume: None,
        size_bytes,
    })
}
