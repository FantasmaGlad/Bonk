// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn unmount_failure_prevents_opening() {
    let source = TempSource::new("unmount", 4096);
    let mut scenario = Scenario::new();
    scenario.unmount = Err("could not unmount /run/media/u/A: target is busy".to_owned());
    let (code, _, err) = write_to_key(&scenario, &source);
    assert_eq!(code, 1);
    assert!(
        err.contains("busy") && err.trim_end().ends_with("[E2003]"),
        "{err}"
    );
    assert_eq!(scenario.log(), ["prepare:/dev/sdb", "unmount:usb-a"]);
}

#[test]
fn insufficient_rights_at_open() {
    let source = TempSource::new("rights", 4096);
    let mut scenario = Scenario::new();
    scenario.open = Err(io::ErrorKind::PermissionDenied);
    let (code, _, err) = write_to_key(&scenario, &source);
    assert_eq!(code, 1);
    assert!(err.trim_end().ends_with("[E4004]"), "{err}");
}

#[test]
fn cancel_before_any_write() {
    let source = TempSource::new("cancel", 1 << 20);
    let mut scenario = Scenario::new();
    scenario.cancel = true;
    let (code, _, err) = write_to_key(&scenario, &source);
    assert_eq!(code, EXIT_CANCELLED);
    assert!(err.trim_end().ends_with("[E4003]"), "{err}");
    assert!(scenario.written(1 << 20).iter().all(|b| *b == 0));
}

#[test]
fn authorization_refusal_unmounts_nothing() {
    let source = TempSource::new("refusal", 1 << 20);
    let mut scenario = Scenario::new();
    scenario.prepare = Err("authorization cancelled".to_owned());
    let (code, _, err) = scenario.run(&["write", "usb-a", &source.arg(), "--yes"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("[E4004]"), "{err}");
    assert!(err.contains("authorization cancelled"), "{err}");
    let log = scenario.log.borrow();
    assert_eq!(*log, ["prepare:/dev/sdb"], "neither unmount nor open");
}

#[test]
fn cancelling_during_authorization_leaves_the_key_mounted() {
    let source = TempSource::new("cancel-authorization", 4096);
    let mut scenario = Scenario::new();
    scenario.cancel_on_prepare = true;
    let (code, _, _) = scenario.run(&["write", "usb-a", &source.arg(), "--yes"]);
    assert_eq!(code, EXIT_CANCELLED);
    assert_eq!(scenario.log(), ["prepare:/dev/sdb"]);
}

#[test]
fn hash_covers_the_written_file_even_if_replaced_meanwhile() {
    let written = TempSource::from_bytes("trap-hash", &[0xAB; 1 << 20]);
    let expected = TempSource::new("expected-hash", 1 << 20);
    let mut reader = std::fs::File::open(&expected.0).unwrap();
    let hash = bonk_core::write::hash_stream(
        &mut reader,
        None,
        bonk_core::write::DEFAULT_CHUNK,
        &mut |_| bonk_core::write::Control::Continue,
    )
    .unwrap();
    let (from, to) = (expected.0.clone(), written.0.clone());
    let mut scenario = Scenario::new();
    scenario.on_first_enumeration = Some(Rc::new(move || {
        std::fs::rename(&from, &to).unwrap();
    }));
    let (code, out, err) = scenario.run(&[
        "write",
        "usb-a",
        &written.arg(),
        "--yes",
        "--mode",
        "raw",
        "--sha256",
        &hash,
    ]);
    assert_eq!(code, EXIT_SOURCE, "{out}\n{err}");
    assert!(err.contains("E3005"), "{err}");
    assert!(scenario.written(1 << 20).iter().all(|b| *b == 0));
}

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

#[test]
fn refused_flush_fails_the_write() {
    let source = TempSource::new("flush", 1 << 20);
    let mut scenario = Scenario::new();
    scenario.faults.flush = true;
    let (code, out, err) = write_to_key(&scenario, &source);
    assert_ne!(code, 0, "{out}");
    assert!(err.contains("SYNCHRONIZE CACHE refused"), "{err}");
    assert!(err.trim_end().ends_with(']'), "error code expected: {err}");
}

#[test]
fn key_unplugged_during_write_stops_everything() {
    let source = TempSource::new("unplugged", 8 << 20);
    let mut scenario = Scenario::new();
    scenario.faults.unplugged_after = Some(4 << 20);
    let (code, out, err) = write_to_key(&scenario, &source);
    assert_ne!(code, 0, "{out}");
    assert!(
        err.contains("the drive disappeared") && err.contains("[E4001]"),
        "{err}"
    );
    assert!(err.trim_end().ends_with(']'), "error code expected: {err}");
    assert!(
        !scenario.log().iter().any(|entry| entry == "drop_cache"),
        "read back tried after unplugging: {:?}",
        scenario.log()
    );
}
