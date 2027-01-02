// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::Arc;

use bonk_core::write::{Control, Phase, Progress};
use bonk_ops::errors::Code;
use bonk_ops::job::{Deps, JobError, Target, WriteJob, WriteMode};

use super::*;

pub(super) fn disk_job(source: &TempSource, mode: WriteMode) -> WriteJob {
    WriteJob {
        target: Target::Disk("usb-a".to_owned()),
        source: source.0.clone(),
        entry: None,
        options: bonk_hal::FilterOptions::default(),
        verify: true,
        repair_gpt: true,
        trace_io: None,
        dry_run: false,
        yes: true,
        expected_sha256: None,
        mode,
        table: bonk_core::format::table::TableKind::Gpt,
        elevation: Elevation::Never,
        force: false,
    }
}

fn windows_iso() -> Vec<u8> {
    use bonk_core::pe::testing::{X86_64, pe};
    let loader = pe(X86_64, &[]);
    bonk_core::udf::testing::build(&[
        ("efi/boot/bootx64.efi", &loader),
        ("sources/install.wim", &[7u8; 4096]),
    ])
}

fn write(
    scenario: &Scenario,
    io: &Io,
    job: &WriteJob,
    progress: &mut dyn FnMut(&Progress) -> Control,
) -> Result<(), JobError> {
    let enumerate = scenario.enumerate();
    let deps = Deps {
        enumerate: &enumerate,
        io,
    };
    bonk_ops::job::write(job, &deps, progress).map(drop)
}

#[test]
fn a_stop_during_the_flush_says_that_the_write_ended() {
    let raw = TempSource::new("stopped-flush", 1 << 20);
    let windows = TempSource::from_bytes("stopped-copy", &windows_iso());
    for (source, size, at) in [
        (&raw, DISK_SIZE as u64, Phase::Flush),
        (&windows, 128 << 20, Phase::Verify),
    ] {
        let scenario = Scenario::sized(size);
        let stopped = Rc::new(Cell::new(false));
        let asked = Rc::clone(&stopped);
        let io = Io {
            cancelled: Box::new(move || asked.get()),
            ..scenario.io()
        };
        let mut last = None;
        let job = disk_job(source, WriteMode::Auto);
        let result = write(&scenario, &io, &job, &mut |p| {
            last = Some(p.phase);
            stopped.set(stopped.get() || p.phase == at);
            Control::Continue
        });
        let error = result.expect_err("stopped");
        assert_eq!(error.code, Code::Cancelled);
        assert_eq!(last, Some(Phase::Verify), "{}", error.message);
        assert!(!error.message.contains("redone"), "{}", error.message);
    }
}

#[test]
fn a_windows_drive_stopped_during_its_read_back_says_that_it_is_written() {
    let source = TempSource::from_bytes("stopped-windows", &windows_iso());
    for (at, message) in [
        (
            Phase::Write,
            "cancelled during the copy: the drive must be redone",
        ),
        (
            Phase::Verify,
            "cancelled while reading back: the drive is written, not checked",
        ),
    ] {
        let scenario = Scenario::sized(128 << 20);
        let job = disk_job(&source, WriteMode::Auto);
        let result = write(&scenario, &scenario.io(), &job, &mut |p| {
            if p.phase == at && p.bytes_done > 0 {
                Control::Cancel
            } else {
                Control::Continue
            }
        });
        let error = result.expect_err("stopped");
        assert_eq!(
            (error.code, error.message.as_str()),
            (Code::Cancelled, message)
        );
    }
}

#[test]
fn the_system_stays_awake_until_a_windows_image_is_read_again() {
    let image = windows_iso();
    let source = TempSource::from_bytes("windows-awake-again", &image);
    let scenario = Scenario::sized(128 << 20);
    let held = Arc::new(());
    let witness = Arc::clone(&held);
    let io = Io {
        awake: Box::new(move |_| Awake::held(Box::new(Arc::clone(&held)))),
        ..scenario.io()
    };
    let job = WriteJob {
        expected_sha256: Some(sha256_of(&image)),
        ..disk_job(&source, WriteMode::Auto)
    };
    let mut seen = Vec::new();
    let result = write(&scenario, &io, &job, &mut |p| {
        seen.push((p.phase, Arc::strong_count(&witness) > 2));
        Control::Continue
    });
    assert!(result.is_ok(), "{:?}", result.err().map(|e| e.message));
    assert_eq!(seen.last(), Some(&(Phase::Source, true)));
    assert_eq!(Arc::strong_count(&witness), 2, "released at the end");
}
