// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

const SIZE: u64 = 9 << 20;

fn filled() -> Scenario {
    let scenario = Scenario::sized(SIZE);
    let content: Vec<u8> = (0..SIZE).map(|i| (i * 7 % 253) as u8).collect();
    scenario
        .device
        .clone()
        .write_at(0, &content)
        .expect("test write");
    scenario
}

fn backup(scenario: &Scenario, file: &TempSource) -> (u8, String, String) {
    scenario.run(&["backup", "usb-a", &file.arg(), "--progress", "none"])
}

#[test]
fn backup_copies_the_whole_drive_without_touching_it() {
    let scenario = filled();
    let file = TempSource::path("backup-copy");
    let (code, out, err) = backup(&scenario, &file);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(file.bytes(), scenario.written(SIZE as usize));
    assert_eq!(
        scenario.log(),
        ["prepare:/dev/sdb", "open:/dev/sdb:ReadOnly", "drop_cache"]
    );
    assert!(out.contains("Backup done: 9.4 MB"), "{out}");
    assert!(
        out.contains(&format!("SHA-256: {}", sha256_of(&file.bytes()))),
        "{out}"
    );
    assert!(
        out.contains("Mounted during the read: /run/media/u/A"),
        "{out}"
    );
}

#[test]
fn backup_refuses_and_leaves_no_partial_file() {
    type Spoil = fn(&mut Scenario);
    let cases: [(&str, Spoil, &str); 3] = [
        (
            "unreadable",
            |s| s.faults.unreadable_from = Some(5 << 20),
            "[E4006]",
        ),
        ("cancelled", |s| s.cancel = true, "[E4003]"),
        (
            "refused",
            |s| s.open = Err(io::ErrorKind::PermissionDenied),
            "[E4004]",
        ),
    ];
    for (label, spoil, code) in cases {
        let mut scenario = filled();
        spoil(&mut scenario);
        let file = TempSource::path(&format!("backup-{label}"));
        let (exit, out, err) = backup(&scenario, &file);
        assert_ne!(exit, 0, "{label}");
        assert_eq!(out, "", "{label}");
        assert!(err.trim_end().ends_with(code), "{label}: {err}");
        assert!(!file.0.exists(), "{label}");
    }
}

#[test]
fn backup_never_replaces_a_file() {
    let scenario = filled();
    let file = TempSource::from_bytes("backup-kept", b"kept");
    let (_, _, err) = backup(&scenario, &file);
    assert!(err.trim_end().ends_with("[E5004]"), "{err}");
    assert_eq!(file.bytes(), b"kept");
    assert_eq!(
        scenario.log(),
        ["prepare:/dev/sdb", "open:/dev/sdb:ReadOnly"]
    );
}

#[test]
fn backup_refuses_a_file_on_the_drive_itself() {
    let scenario = filled();
    let (code, _, err) = scenario.run(&[
        "backup",
        "usb-a",
        "/run/media/u/A/saved/key.img",
        "--progress",
        "none",
    ]);
    assert_eq!(code, EXIT_TARGET_REFUSED);
    assert!(err.contains("is on the drive to back up"), "{err}");
    assert_eq!(scenario.log(), Vec::<String>::new());
}

#[test]
fn backup_json_names_the_file_and_its_hash() {
    let scenario = filled();
    let file = TempSource::path("backup-json");
    let (code, out, _) = scenario.run(&[
        "backup",
        "usb-a",
        &file.arg(),
        "--progress",
        "none",
        "--json",
    ]);
    assert_eq!(code, 0);
    let done: serde_json::Value = serde_json::from_str(&out).expect("JSON result");
    assert_eq!(done["event"], "result");
    assert_eq!(done["destination"], file.arg());
    assert_eq!(done["read"]["bytes"], SIZE);
    assert_eq!(done["read"]["sha256"], sha256_of(&file.bytes()));
    assert_eq!(done["mounted"][0], "/run/media/u/A");
}
