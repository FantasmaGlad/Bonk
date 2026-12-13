#![allow(clippy::unwrap_used)]

use bonk_hal::{Disk, EnumerateError};
use bonk_optical::sim::Sim;

use super::bench::*;
use super::*;

fn verify(bench: &Bench) -> Result<DiscVerifyDone, JobError> {
    let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
    let io = bench.io();
    let deps = Deps {
        enumerate: &enumerate,
        io: &io,
    };
    let job = DiscVerifyJob {
        drive: DRIVE_ID.to_owned(),
        source: bench.image.clone(),
        entry: None,
    };
    verify_disc(&job, &bench.optical(), &deps, &mut |_| Control::Continue)
}

fn burned(sim: Sim, name: &str) -> Bench {
    let bench = Bench::new(sim, name, &image(5000));
    let job = BurnJob {
        verify: false,
        ..bench.job()
    };
    bench.run(&job).0.unwrap();
    bench
}

#[test]
fn a_burned_disc_is_compared_with_its_image_without_opening_it_for_writing() {
    let bench = burned(Sim::blank(CD_R, CD_R_BLOCKS), "verify-same");
    bench.opened.borrow_mut().clear();
    let done = verify(&bench).unwrap();
    assert_eq!(done.event, "result");
    assert_eq!(done.drive.id, DRIVE_ID);
    assert_eq!(done.image_bytes, 5000);
    assert_eq!(done.disc_bytes, 3 * 2048);
    assert_eq!(done.sha256.len(), 64);
    assert_eq!(*bench.opened.borrow(), [Access::ReadOnly]);
}

#[test]
fn a_disc_that_differs_from_the_image_fails_the_comparison() {
    let bench = burned(Sim::blank(CD_R, CD_R_BLOCKS), "verify-other");
    std::fs::write(&bench.image, vec![7u8; 5000]).unwrap();
    assert_eq!(code_of(verify(&bench)), Some(Code::VerifyMismatch));
    let misread = burned(
        Sim::blank(CD_R, CD_R_BLOCKS).corrupting_reads(),
        "verify-misread",
    );
    assert_eq!(code_of(verify(&misread)), Some(Code::VerifyMismatch));
}

#[test]
fn an_image_longer_than_the_recorded_disc_is_refused_before_reading() {
    let bench = burned(Sim::blank(CD_R, CD_R_BLOCKS), "verify-longer");
    std::fs::write(&bench.image, image(7000)).unwrap();
    let error = verify(&bench).unwrap_err();
    assert_eq!(error.code, Code::VerifyMismatch);
    assert!(
        error.message.contains("fewer than the 7000"),
        "{}",
        error.message
    );
}

#[test]
fn a_blank_disc_or_an_unknown_drive_is_refused() {
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "verify-blank", &image(5000));
    assert_eq!(code_of(verify(&bench)), Some(Code::DiscRefused));
    assert!(is_optical_drive(DRIVE_ID, &bench.optical()));
    assert!(!is_optical_drive("usb-Other-0:0", &bench.optical()));
    assert!(!is_optical_drive(DRIVE_ID, &Optical::default()));
}

fn code_of(result: Result<DiscVerifyDone, JobError>) -> Option<Code> {
    result.err().map(|e| e.code)
}
