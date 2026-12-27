// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io;

use super::{BulkScsi, usb_drive};
use crate::Burner;
use crate::drive::Drive;
use crate::error::OpticalError;
use crate::mmc::Mmc;
use crate::scsi::Scsi;

fn failed(source: io::Error) -> OpticalError {
    OpticalError::Open {
        path: "the drive termux-usb handed over".to_owned(),
        source,
    }
}

pub(crate) fn drives() -> Option<Result<Vec<Drive>, OpticalError>> {
    let handed = bonk_hal::handed_over()?;
    Some(handed.map_err(failed).and_then(|handed| {
        usb_drive(handed.transport, handed.id, handed.node).map(|found| found.into_iter().collect())
    }))
}

pub(crate) fn open(drive: &Drive) -> Option<Result<Burner, OpticalError>> {
    let handed = bonk_hal::handed_over()?;
    Some(handed.map_err(failed).and_then(|handed| {
        if handed.node != drive.path {
            let source = io::Error::new(
                io::ErrorKind::NotFound,
                format!("only {} was handed over by termux-usb", handed.node),
            );
            return Err(OpticalError::Open {
                path: drive.path.clone(),
                source,
            });
        }
        let transport: Box<dyn Scsi + Send> = Box::new(BulkScsi::new(handed.transport));
        Ok(Mmc::new(transport))
    }))
}
