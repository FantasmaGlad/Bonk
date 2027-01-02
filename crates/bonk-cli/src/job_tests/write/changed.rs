// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::format::table::TableKind;
use bonk_core::write::{Control, Phase, Progress};
use bonk_hal::{EnumerateError, FilterOptions};
use bonk_ops::errors::Code;
use bonk_ops::job::{Deps, JobError, Target, WriteJob, WriteMode};

use super::*;
use crate::job_tests::archive::{qcow2_plain, vhd_fixed, vhdx_dynamic, vmdk_sparse};
use crate::job_tests::compressed::gzip_stored;

type Change = fn(&std::path::Path);

fn changed_during_the_unmount(source: &TempSource, change: Change) -> Scenario {
    let mut scenario = Scenario::new();
    let path = source.0.clone();
    scenario.on_unmount = Some(Rc::new(move || change(&path)));
    scenario
}

fn overwrite(path: &std::path::Path) {
    use std::io::{Seek, SeekFrom, Write};
    let mut file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.seek(SeekFrom::Start(512 << 10)).unwrap();
    file.write_all(b"changed").unwrap();
}

fn cut(path: &std::path::Path) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_len(512 << 10).unwrap();
}

#[test]
fn an_image_changed_between_its_check_and_the_write_is_not_a_success() {
    let sha256 = |source: &TempSource| sha256_of(&source.bytes());
    let cases: [(Change, bool); 3] = [(overwrite, true), (cut, true), (cut, false)];
    for (change, hashed) in cases {
        let source = TempSource::new("changing", 1 << 20);
        let (path, hash) = (source.arg(), sha256(&source));
        let mut args = vec!["write", "usb-a", &path, "--yes", "--mode", "raw"];
        if hashed {
            args.extend(["--sha256", &hash]);
        }
        let scenario = changed_during_the_unmount(&source, change);
        let (code, out, err) = scenario.run(&args);
        assert_eq!(code, EXIT_VERIFY_FAILED, "{out}{err}");
        assert!(err.contains("the image changed"), "{err}");
        assert!(err.trim_end().ends_with("[E4002]"), "{err}");
    }
}

fn image(seed: usize) -> Vec<u8> {
    (0..1usize << 20)
        .map(|i| ((i + if i < 512 << 10 { 0 } else { seed }) % 251) as u8)
        .collect()
}

fn hashed_write(scenario: &Scenario, source: &TempSource, more: &[&str]) -> (u8, String, String) {
    let (path, hash) = (source.arg(), sha256_of(&source.bytes()));
    let args = ["write", "usb-a", &path, "--yes", "--json", "--sha256"];
    scenario.run(&[&args, [hash.as_str()].as_slice(), more].concat())
}

fn refused_once_rewritten(name: &str, size: u64, before: &[u8], after: &[u8], more: &[&str]) {
    assert_eq!(before.len(), after.len(), "{name}");
    let source = TempSource::from_bytes(name, before);
    let (code, out, err) = hashed_write(&Scenario::sized(size), &source, more);
    assert_eq!((code, err.as_str()), (0, ""), "{name}: {out}");
    let done: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(done["sha256_checked"], true, "{name}: {out}");

    let mut scenario = Scenario::sized(size);
    let (path, after) = (source.0.clone(), after.to_vec());
    scenario.on_unmount = Some(Rc::new(move || std::fs::write(&path, &after).unwrap()));
    let (code, out, err) = hashed_write(&scenario, &source, more);
    assert_eq!(code, EXIT_VERIFY_FAILED, "{name}: {out}{err}");
    assert!(!out.contains("sha256_checked"), "{name}: {out}");
    assert!(err.contains("the image changed"), "{name}: {err}");
    assert!(err.trim_end().ends_with("[E4002]"), "{name}: {err}");
}

fn refused_as_a_container(name: &str, of: fn(&[u8]) -> Vec<u8>) {
    let (before, after) = (of(&image(0)), of(&image(7)));
    let raw = ["--mode", "raw", "--progress", "none"];
    refused_once_rewritten(name, DISK_SIZE as u64, &before, &after, &raw);
}

#[test]
fn a_qcow2_rewritten_after_its_hash_check_is_not_said_to_match() {
    refused_as_a_container("changing-qcow2", qcow2_plain);
}

#[test]
fn a_vhd_rewritten_after_its_hash_check_is_not_said_to_match() {
    refused_as_a_container("changing-vhd", vhd_fixed);
}

#[test]
fn a_vmdk_rewritten_after_its_hash_check_is_not_said_to_match() {
    refused_as_a_container("changing-vmdk", vmdk_sparse);
}

#[test]
fn a_vhdx_rewritten_after_its_hash_check_is_not_said_to_match() {
    refused_as_a_container("changing-vhdx", vhdx_dynamic);
}

#[test]
fn a_compressed_image_rewritten_after_its_hash_check_is_not_said_to_match() {
    refused_as_a_container("changing-gz", gzip_stored);
}

#[test]
fn a_windows_iso_rewritten_after_its_hash_check_is_not_said_to_match() {
    use bonk_core::pe::testing::{X86_64, pe};
    let iso = |changed: u8| {
        let mut wim = [7u8; 4096];
        wim[1000..2000].fill(changed);
        let loader = pe(X86_64, &[]);
        bonk_core::udf::testing::build(&[
            ("efi/boot/bootx64.efi", &loader),
            ("sources/install.wim", &wim),
        ])
    };
    let quiet = ["--progress", "none"];
    refused_once_rewritten("changing-windows", 128 << 20, &iso(7), &iso(9), &quiet);
}

#[test]
fn a_compressed_image_rewritten_after_its_rehearsal_is_not_a_success() {
    let source = TempSource::from_bytes("rehearsed-gz", &gzip_stored(&image(0)));
    let mut scenario = Scenario::new();
    let path = source.0.clone();
    scenario.on_unmount = Some(Rc::new(move || {
        std::fs::write(&path, gzip_stored(&image(7))).unwrap();
    }));
    let args = ["write", "usb-a", &source.arg(), "--yes", "--mode", "raw"];
    let (code, out, err) = scenario.run(&args);
    assert_eq!(code, EXIT_VERIFY_FAILED, "{out}{err}");
    assert!(err.contains("the image changed"), "{err}");
    assert!(err.trim_end().ends_with("[E4002]"), "{err}");
}

fn raw_job(source: &TempSource) -> WriteJob {
    WriteJob {
        target: Target::Image {
            path: TempSource::path("changing-target").0.clone(),
            size: Some(DISK_SIZE as u64),
        },
        source: source.0.clone(),
        entry: None,
        options: FilterOptions::default(),
        verify: true,
        repair_gpt: false,
        trace_io: None,
        dry_run: false,
        yes: true,
        expected_sha256: Some(sha256_of(&source.bytes())),
        mode: WriteMode::Raw,
        table: TableKind::Gpt,
        elevation: Elevation::Never,
        force: false,
    }
}

fn failure_of_a_write(
    source: &TempSource,
    report: &mut dyn FnMut(&Progress) -> Control,
) -> JobError {
    let target = TempSource::path("changing-target");
    let job = WriteJob {
        target: Target::Image {
            path: target.0.clone(),
            size: Some(DISK_SIZE as u64),
        },
        ..raw_job(source)
    };
    let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
    let deps = Deps {
        enumerate: &enumerate,
        io: &Io::default(),
    };
    bonk_ops::job::write(&job, &deps, report).err().unwrap()
}

#[test]
fn a_cancel_while_the_written_image_is_read_again_is_a_cancel() {
    let source = TempSource::from_bytes("cancel-reading-again", &vhd_fixed(&image(0)));
    let mut phases = Vec::new();
    let error = failure_of_a_write(&source, &mut |progress| {
        if phases.last() != Some(&progress.phase) {
            phases.push(progress.phase);
        }
        match phases.as_slice() {
            [.., Phase::Verify, Phase::Source] => Control::Cancel,
            _ => Control::Continue,
        }
    });
    assert_eq!(error.code, Code::Cancelled, "{phases:?}");
    assert!(
        error.message.contains("written, not confirmed"),
        "{}",
        error.message
    );
}

#[test]
fn an_image_put_back_after_other_bytes_were_written_is_not_a_success() {
    let source = TempSource::from_bytes("put-back", &image(0));
    let error = failure_of_a_write(&source, &mut |progress| {
        if progress.phase == Phase::Write {
            let held = image(if progress.bytes_done == 0 { 7 } else { 0 });
            std::fs::write(&source.0, held).unwrap();
        }
        Control::Continue
    });
    assert_eq!(error.code, Code::VerifyMismatch, "{}", error.message);
}

#[test]
fn the_system_stays_awake_until_the_image_is_read_again() {
    let source = TempSource::from_bytes("awake-reading-again", &vhd_fixed(&image(0)));
    let scenario = Scenario::new();
    let held = std::sync::Arc::new(());
    let witness = std::sync::Arc::clone(&held);
    let io = Io {
        awake: Box::new(move |_| {
            bonk_hal::awake::Awake::held(Box::new(std::sync::Arc::clone(&held)))
        }),
        ..scenario.io()
    };
    let enumerate = scenario.enumerate();
    let deps = Deps {
        enumerate: &enumerate,
        io: &io,
    };
    let job = WriteJob {
        target: Target::Disk("usb-a".to_owned()),
        ..raw_job(&source)
    };
    let mut seen = Vec::new();
    let result = bonk_ops::job::write(&job, &deps, &mut |progress| {
        seen.push((progress.phase, std::sync::Arc::strong_count(&witness) > 2));
        Control::Continue
    });
    assert!(result.is_ok(), "{:?}", result.err().map(|e| e.message));
    assert_eq!(seen.last(), Some(&(Phase::Source, true)));
    assert_eq!(
        std::sync::Arc::strong_count(&witness),
        2,
        "released at the end"
    );
}
