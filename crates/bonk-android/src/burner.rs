// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io;
use std::path::PathBuf;

use bonk_core::BlockError;
use bonk_hal::{Elevation, usb_id};
use bonk_ops::errors::Code;
use bonk_ops::job::{self, BurnJob, Deps, Optical};
use bonk_ui::burn::Choice;
use bonk_ui::event::{Event, Outcome};
use bonk_ui::model::Model;
use serde::{Deserialize, Serialize};

use crate::screen::{MODEL, lock};
use crate::writer::{android_io, finished, push, report};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    pub erase: bool,
    pub test: bool,
    pub speed: Option<u16>,
    pub copies: u16,
    pub verify: bool,
}

impl From<Choice> for Options {
    fn from(choice: Choice) -> Self {
        Self {
            erase: choice.options.erase,
            test: choice.options.test,
            speed: choice.options.speed,
            copies: choice.copies,
            verify: choice.verify,
        }
    }
}

pub struct Request<'a> {
    pub drive_id: &'a str,
    pub device: &'a str,
    pub serial: &'a str,
    pub source: &'a str,
    pub sha256: Option<String>,
    pub options: Options,
}

fn same_burner(model: &Model, request: &Request<'_>) -> Result<(), String> {
    let chosen = model
        .drive(request.drive_id)
        .ok_or_else(|| format!("{} is no longer connected", request.drive_id))?;
    let serial = (!request.serial.is_empty()).then_some(request.serial);
    let opened = usb_id(request.device, serial);
    if chosen.path == request.device && opened == request.drive_id {
        return Ok(());
    }
    Err(format!(
        "{} was chosen at {}; the drive opened is {opened} at {}",
        request.drive_id, chosen.path, request.device
    ))
}

#[must_use]
pub fn burn_job(request: &Request<'_>) -> BurnJob {
    let options = request.options;
    BurnJob {
        drive: request.drive_id.to_owned(),
        source: PathBuf::from(request.source),
        expected_sha256: request.sha256.clone(),
        verify: options.verify,
        erase: options.erase,
        test: options.test,
        speed: options.speed,
        copies: options.copies,
        dry_run: false,
        yes: true,
        elevation: Elevation::Never,
    }
}

pub(crate) fn refuse(code: Code, message: String) {
    push(Event::Finished(Outcome::Failed {
        code: Some(code.id().to_owned()),
        message,
    }));
}

pub fn burn(request: &Request<'_>, optical: &Optical) {
    let checked = same_burner(&lock(&MODEL), request);
    if let Err(message) = checked {
        refuse(Code::IdentityChanged, message);
        return;
    }
    let io = android_io(Vec::new, || {
        Err(BlockError::Io(io::Error::other(
            "a burner is not opened as a disk",
        )))
    });
    let enumerate = || Ok(Vec::new());
    let deps = Deps {
        enumerate: &enumerate,
        io: &io,
    };
    push(finished(job::burn(
        &burn_job(request),
        optical,
        &deps,
        &mut report,
    )));
}

#[cfg(test)]
mod tests {
    use bonk_ops::job::UsbBurner;
    use bonk_ui::burn::BurnMessage;
    use bonk_ui::model::Message;

    use super::*;

    fn request<'a>(device: &'a str, serial: &'a str) -> Request<'a> {
        Request {
            drive_id: "usb-S7-001-004",
            device,
            serial,
            source: "/x.iso",
            sha256: None,
            options: Options {
                erase: true,
                test: false,
                speed: Some(4),
                copies: 2,
                verify: false,
            },
        }
    }

    #[test]
    fn the_opened_burner_must_be_the_chosen_one() {
        let mut model = Model::default();
        let burner = UsbBurner {
            model: "Burner".to_owned(),
            records: Vec::new(),
            disc: None,
        };
        let id = "usb-S7-001-004".to_owned();
        let listed = vec![burner.info(id, "/dev/bus/usb/001/004".to_owned())];
        let _ = model.update(Message::Burn(BurnMessage::Drives(Ok(listed))));
        assert!(same_burner(&model, &request("/dev/bus/usb/001/004", "S7")).is_ok());
        assert!(same_burner(&model, &request("/dev/bus/usb/001/004", "S8")).is_err());
        assert!(same_burner(&model, &request("/dev/bus/usb/001/005", "S7")).is_err());
        assert!(same_burner(&Model::default(), &request("/dev/bus/usb/001/004", "S7")).is_err());
        let job = burn_job(&request("/dev/bus/usb/001/004", "S7"));
        assert_eq!(
            (job.erase, job.test, job.speed, job.copies, job.verify),
            (true, false, Some(4), 2, false)
        );
        assert!(job.yes && !job.dry_run);
    }
}
