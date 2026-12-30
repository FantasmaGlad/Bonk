// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io;

use bonk_core::msc::BulkTransport;
use bonk_hal::Bus;
use bonk_optical::{
    BulkScsi, Disc, DiscState, Drive, KINDS, Kind, Mmc, OpticalError, Scsi, usb_drive,
};
use serde::{Deserialize, Serialize};

use super::disc::refused;
use super::{DriveInfo, Optical};
use crate::errors::Code;
use crate::job::types::JobError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbBurner {
    pub model: String,
    pub records: Vec<u16>,
    pub disc: Option<UsbDisc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbDisc {
    pub profile: Option<u16>,
    pub state: Option<String>,
    pub size_bytes: Option<u64>,
}

fn kind_of(profile: u16) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.mmc == profile)
}

impl UsbBurner {
    fn of(drive: &Drive) -> Self {
        Self {
            model: drive.model.clone(),
            records: drive.records.iter().map(|kind| kind.mmc).collect(),
            disc: drive.disc.as_ref().map(|disc| UsbDisc {
                profile: disc.kind.map(|kind| kind.mmc),
                state: disc.state.map(|state| state.name().to_owned()),
                size_bytes: disc.size_bytes,
            }),
        }
    }

    #[must_use]
    pub fn info(&self, id: String, path: String) -> DriveInfo {
        let drive = Drive {
            id,
            path,
            model: self.model.clone(),
            bus: Bus::Usb,
            serial: None,
            location: None,
            records: self.records.iter().copied().filter_map(kind_of).collect(),
            disc: self.disc.as_ref().map(|disc| Disc {
                kind: disc.profile.and_then(kind_of),
                state: disc.state.as_deref().and_then(DiscState::from_udev),
                volume: None,
                size_bytes: disc.size_bytes,
            }),
            mount_points: Vec::new(),
        };
        DriveInfo::from(&drive)
    }
}

pub fn usb_burner<T: BulkTransport>(transport: T) -> Result<Option<UsbBurner>, JobError> {
    usb_drive(transport, String::new(), String::new())
        .map(|found| found.as_ref().map(UsbBurner::of))
        .map_err(|error| refused(error, Code::EnumerationFailed))
}

impl Optical {
    pub fn usb<T, F>(open: F, id: String, path: String) -> Self
    where
        T: BulkTransport + Send + 'static,
        F: Fn() -> io::Result<T> + Clone + 'static,
    {
        let listed = open.clone();
        Self {
            drives: Box::new(move || {
                let transport = listed().map_err(|source| OpticalError::Open {
                    path: path.clone(),
                    source,
                })?;
                let found = usb_drive(transport, id.clone(), path.clone())?;
                Ok(found.into_iter().collect())
            }),
            open: Box::new(move |drive, _| {
                let transport = open().map_err(|source| OpticalError::Open {
                    path: drive.path.clone(),
                    source,
                })?;
                let scsi: Box<dyn Scsi + Send> = Box::new(BulkScsi::new(transport));
                Ok(Mmc::new(scsi))
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_probed_burner_is_rebuilt_as_the_drive_it_described() {
        let probed = UsbBurner {
            model: "HL-DT-ST DVDRAM GP65NB60".to_owned(),
            records: vec![0x09, 0x0A, 0x11],
            disc: Some(UsbDisc {
                profile: Some(0x09),
                state: Some("blank".to_owned()),
                size_bytes: None,
            }),
        };
        let info = probed.info("usb-001-004".to_owned(), "/dev/bus/usb/001/004".to_owned());
        assert_eq!(info.records, ["CD-R", "CD-RW", "DVD-R"]);
        assert_eq!(info.families, ["CD", "DVD"]);
        let disc = info.disc.clone().map(|disc| (disc.kind, disc.state));
        assert_eq!(disc, Some((Some("CD-R"), Some("blank"))));
        let drive = Drive {
            id: info.id,
            path: info.path,
            model: info.model,
            bus: info.bus,
            serial: None,
            location: None,
            records: probed.records.iter().copied().filter_map(kind_of).collect(),
            disc: Some(Disc {
                kind: kind_of(0x09),
                state: Some(DiscState::Blank),
                volume: None,
                size_bytes: None,
            }),
            mount_points: Vec::new(),
        };
        assert_eq!(UsbBurner::of(&drive), probed);
    }
}
