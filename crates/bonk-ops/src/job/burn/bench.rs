// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bonk_core::write::Phase;
use bonk_hal::awake::Awake;
use bonk_hal::{Bus, Disk, EnumerateError};
use bonk_optical::sim::Sim;
use bonk_optical::{Data, Mmc, Scsi, ScsiError};

use super::*;
use crate::job::types::Io;

pub(super) const CD_R: u16 = 0x09;
pub(super) const CD_RW: u16 = 0x0A;
pub(super) const CD_R_BLOCKS: u32 = 359_844;
pub(super) const DRIVE_ID: &str = "usb-Test_Burner_0001-0:0";

pub(super) struct Shared(pub(super) Arc<Mutex<Sim>>);

impl Scsi for Shared {
    fn execute(
        &mut self,
        cdb: &[u8],
        data: Data<'_>,
        timeout: Duration,
    ) -> Result<usize, ScsiError> {
        self.0.lock().unwrap().execute(cdb, data, timeout)
    }
}

pub(super) struct Bench {
    pub(super) sim: Arc<Mutex<Sim>>,
    pub(super) opened: Rc<RefCell<Vec<Access>>>,
    pub(super) awake: Rc<RefCell<Vec<String>>>,
    pub(super) mounts: Vec<String>,
    pub(super) image: PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.image);
    }
}

impl Bench {
    pub(super) fn new(sim: Sim, name: &str, image: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("bonk-burn-{}-{name}", std::process::id()));
        std::fs::write(&path, image).unwrap();
        Self {
            sim: Arc::new(Mutex::new(sim)),
            opened: Rc::new(RefCell::new(Vec::new())),
            awake: Rc::new(RefCell::new(Vec::new())),
            mounts: Vec::new(),
            image: path,
        }
    }

    pub(super) fn mounted(mut self, mounts: &[&str]) -> Self {
        self.mounts = mounts.iter().map(|mount| (*mount).to_owned()).collect();
        self
    }

    pub(super) fn optical(&self) -> Optical {
        let (sim, opened) = (Arc::clone(&self.sim), Rc::clone(&self.opened));
        let mounts = self.mounts.clone();
        Optical {
            drives: Box::new(move || {
                Ok(vec![Drive {
                    mount_points: mounts.clone(),
                    ..drive()
                }])
            }),
            open: Box::new(move |_, access| {
                opened.borrow_mut().push(access);
                let transport: Box<dyn Scsi + Send> = Box::new(Shared(Arc::clone(&sim)));
                Ok(Mmc::new(transport))
            }),
        }
    }

    pub(super) fn io(&self) -> Io {
        let awake = Rc::clone(&self.awake);
        Io {
            awake: Box::new(move |why| {
                awake.borrow_mut().push(why.to_owned());
                Awake::held(Box::new(()))
            }),
            ..Io::default()
        }
    }

    pub(super) fn job(&self) -> BurnJob {
        BurnJob {
            drive: DRIVE_ID.to_owned(),
            source: self.image.clone(),
            expected_sha256: None,
            verify: true,
            erase: false,
            test: false,
            speed: None,
            copies: 1,
            dry_run: false,
            yes: true,
            elevation: Elevation::Never,
        }
    }

    pub(super) fn run(&self, job: &BurnJob) -> (Result<BurnDone, JobError>, Vec<Phase>) {
        self.run_with(job, &self.io())
    }

    pub(super) fn run_with(
        &self,
        job: &BurnJob,
        io: &Io,
    ) -> (Result<BurnDone, JobError>, Vec<Phase>) {
        let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
        let deps = Deps {
            enumerate: &enumerate,
            io,
        };
        let mut phases = Vec::new();
        let result = burn(job, &self.optical(), &deps, &mut |p| {
            if phases.last() != Some(&p.phase) {
                phases.push(p.phase);
            }
            Control::Continue
        });
        (result, phases)
    }
}

pub(super) fn drive() -> Drive {
    Drive {
        id: DRIVE_ID.to_owned(),
        path: "/dev/sr9".to_owned(),
        model: "Test Burner".to_owned(),
        bus: Bus::Usb,
        serial: None,
        location: None,
        records: Vec::new(),
        disc: None,
        mount_points: Vec::new(),
    }
}

pub(super) fn image(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8 + 1).collect()
}

pub(super) fn code(result: Result<BurnDone, JobError>) -> Option<Code> {
    result.err().map(|e| e.code)
}
