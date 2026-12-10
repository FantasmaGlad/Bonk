#![allow(clippy::unwrap_used)]

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bonk_core::write::Phase;
use bonk_hal::{Bus, Disk, EnumerateError};
use bonk_optical::sim::{POP_UP, Sim};
use bonk_optical::{BLOCK, Data, Mmc, Scsi, ScsiError};

use super::*;
use crate::job::types::Io;

const CD_R: u16 = 0x09;
const CD_R_BLOCKS: u32 = 359_844;
const DRIVE_ID: &str = "usb-Test_Burner_0001-0:0";

struct Shared(Arc<Mutex<Sim>>);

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

struct Bench {
    sim: Arc<Mutex<Sim>>,
    opened: Rc<Cell<u32>>,
    image: PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.image);
    }
}

impl Bench {
    fn new(sim: Sim, name: &str, image: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("bonk-burn-{}-{name}", std::process::id()));
        std::fs::write(&path, image).unwrap();
        Self {
            sim: Arc::new(Mutex::new(sim)),
            opened: Rc::new(Cell::new(0)),
            image: path,
        }
    }

    fn optical(&self) -> Optical {
        let (sim, opened) = (Arc::clone(&self.sim), Rc::clone(&self.opened));
        Optical {
            drives: Box::new(|| Ok(vec![drive()])),
            open: Box::new(move |_| {
                opened.set(opened.get() + 1);
                let transport: Box<dyn Scsi + Send> = Box::new(Shared(Arc::clone(&sim)));
                Ok(Mmc::new(transport))
            }),
        }
    }

    fn job(&self) -> BurnJob {
        BurnJob {
            drive: DRIVE_ID.to_owned(),
            source: self.image.clone(),
            expected_sha256: None,
            verify: true,
            dry_run: false,
            yes: true,
        }
    }

    fn run(&self, job: &BurnJob) -> (Result<BurnDone, JobError>, Vec<Phase>) {
        let io = Io::default();
        self.run_with(job, &io)
    }

    fn run_with(&self, job: &BurnJob, io: &Io) -> (Result<BurnDone, JobError>, Vec<Phase>) {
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

fn drive() -> Drive {
    Drive {
        id: DRIVE_ID.to_owned(),
        path: "/dev/sr9".to_owned(),
        model: "Test Burner".to_owned(),
        bus: Bus::Usb,
        records: Vec::new(),
        disc: None,
        mount_points: Vec::new(),
    }
}

fn image(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8 + 1).collect()
}

fn code(result: Result<BurnDone, JobError>) -> Option<Code> {
    result.err().map(|e| e.code)
}

#[test]
fn a_blank_cd_r_is_burned_then_read_back() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "burned", &image(5000));
    let (result, phases) = bench.run(&bench.job());
    let done = result.unwrap();
    assert_eq!(done.event, "result");
    assert_eq!(done.disc.kind, "CD-R");
    assert_eq!(done.image_bytes, 5000);
    assert_eq!(done.burned.map(|b| (b.start_block, b.blocks)), Some((0, 3)));
    assert!(done.verified);
    assert!(matches!(done.tray, Some(Tray::Reloaded)));
    assert!(!bench.sim.lock().unwrap().is_open());
    assert_eq!(
        phases,
        [Phase::Source, Phase::Write, Phase::Close, Phase::Verify]
    );
    let again = bench.run(&bench.job()).0;
    assert_eq!(code(again), Some(Code::DiscRefused));
}

#[test]
fn a_dry_run_reads_the_disc_and_burns_nothing() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "plan", &image(3 * BLOCK));
    let job = BurnJob {
        dry_run: true,
        yes: false,
        ..bench.job()
    };
    let (result, phases) = bench.run(&job);
    let plan = result.unwrap();
    assert_eq!(plan.event, "plan");
    assert!(plan.burned.is_none());
    assert_eq!(plan.disc.free_bytes, u64::from(CD_R_BLOCKS) * BLOCK as u64);
    assert_eq!(phases, [Phase::Source]);
    assert!(plan.tray.is_none());
    assert!(bench.run(&bench.job()).0.is_ok());
}

#[test]
fn closing_progress_is_shown_as_a_share_of_the_image() {
    let mut seen = Vec::new();
    let mut record = |p: &Progress| {
        seen.push((p.phase, p.bytes_done));
        Control::Continue
    };
    let mut report = disc::shown(1000, &mut record);
    report(bonk_optical::Phase::Closing { progress: None });
    report(bonk_optical::Phase::Closing {
        progress: Some(0x8000),
    });
    drop(report);
    assert_eq!(seen, [(Phase::Close, 1000), (Phase::Close, 500)]);
}

#[test]
fn a_tray_the_drive_cannot_pull_back_is_left_out() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS).loading(POP_UP, true);
    let bench = Bench::new(sim, "pop-up", &image(BLOCK));
    let done = bench.run(&bench.job()).0.unwrap();
    assert!(matches!(done.tray, Some(Tray::Ejected)));
    assert!(bench.sim.lock().unwrap().is_open());
}

#[test]
fn discs_that_cannot_take_the_image_are_refused() {
    let closed = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS).closed(), "closed", &image(10));
    assert_eq!(code(closed.run(&closed.job()).0), Some(Code::DiscRefused));
    let empty = Bench::new(Sim::blank(0, 0), "empty", &image(10));
    assert_eq!(code(empty.run(&empty.job()).0), Some(Code::DiscRefused));
    let small = Bench::new(Sim::blank(CD_R, 2), "small", &image(2 * BLOCK + 1));
    assert_eq!(code(small.run(&small.job()).0), Some(Code::SourceTooLarge));
}

#[test]
fn a_disc_read_back_wrong_fails_the_verification() {
    let sim = Sim::blank(CD_R, CD_R_BLOCKS).corrupting_reads();
    let bench = Bench::new(sim, "corrupt", &image(4 * BLOCK));
    assert_eq!(code(bench.run(&bench.job()).0), Some(Code::VerifyMismatch));
    let unchecked = Bench::new(
        Sim::blank(CD_R, CD_R_BLOCKS).corrupting_reads(),
        "unchecked",
        &image(BLOCK),
    );
    let job = BurnJob {
        verify: false,
        ..unchecked.job()
    };
    assert!(!unchecked.run(&job).0.unwrap().verified);
}

#[test]
fn nothing_opens_the_drive_without_yes_or_with_a_wrong_hash() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "refused", &image(BLOCK));
    let unconfirmed = BurnJob {
        yes: false,
        ..bench.job()
    };
    assert_eq!(
        code(bench.run(&unconfirmed).0),
        Some(Code::ConfirmationRequired)
    );
    let wrong = BurnJob {
        expected_sha256: Some("0".repeat(64)),
        ..bench.job()
    };
    assert_eq!(code(bench.run(&wrong).0), Some(Code::SourceHashMismatch));
    let cancelled = Io {
        cancelled: Box::new(|| true),
        ..Io::default()
    };
    assert_eq!(
        code(bench.run_with(&bench.job(), &cancelled).0),
        Some(Code::Cancelled)
    );
    assert_eq!(bench.opened.get(), 0);
}

#[test]
fn an_unknown_drive_names_the_detected_ones() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "unknown", &image(BLOCK));
    let job = BurnJob {
        drive: "/dev/sr0".to_owned(),
        ..bench.job()
    };
    let error = bench.run(&job).0.err().unwrap();
    assert_eq!(error.code, Code::DiskNotFound);
    assert!(error.message.contains(DRIVE_ID), "{}", error.message);
}
