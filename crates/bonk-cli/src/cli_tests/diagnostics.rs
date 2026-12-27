// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn diagnose_writes_a_json_report_to_stdout() -> Result<(), serde_json::Error> {
    let (code, out, _) = run_cli(&["diagnose"], sample());
    assert_eq!(code, 0);
    let json: Value = serde_json::from_str(&out)?;
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["enumeration"]["ok"], true);
    assert_eq!(
        json["enumeration"]["disks"].as_array().map(Vec::len),
        Some(3)
    );
    Ok(())
}

#[test]
fn diagnose_reports_an_enumeration_failure_with_code_zero() -> Result<(), serde_json::Error> {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = execute(
        ["bonk", "diagnose"],
        &Env::default(),
        &mut out,
        &mut err,
        |_| Ok(()),
        || Err(EnumerateError::Unsupported { os: "test" }),
        |_| Ok(()),
    );
    assert_eq!(code, 0);
    let json: Value = serde_json::from_slice(&out)?;
    assert_eq!(json["enumeration"]["ok"], false);
    Ok(())
}

#[test]
fn debug_filter_explains_an_offered_disk() {
    let (code, out, err) = run_cli(&["debug", "filter", "usb-key"], sample());
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("[VERDICT  ] bus"), "{out}");
    assert!(!out.contains('§'), "{out}");
    assert!(out.contains("Verdict: offered"), "{out}");
    assert!(!out.contains("APPLIED  "), "{out}");
}

#[test]
fn debug_filter_explains_a_refusal_rule_by_rule() -> Result<(), serde_json::Error> {
    let (code, out, _) = run_cli(&["debug", "filter", "nvme-system"], sample());
    assert_eq!(code, 0);
    assert!(out.contains("[APPLIED  ] system_volume"), "{out}");
    assert!(out.contains("Verdict: forbidden"), "{out}");

    let (_, json, _) = run_cli(&["debug", "filter", "nvme-system", "--json"], sample());
    let value: Value = serde_json::from_str(&json)?;
    assert_eq!(value["schema_version"], 2);
    assert_eq!(value["verdict"]["verdict"], "excluded");
    let rules = value["rules"].as_array().map_or(&[][..], Vec::as_slice);
    assert!(
        rules
            .iter()
            .any(|r| r["rule"] == "system_volume" && r["fired"] == true)
    );
    assert!(
        rules
            .iter()
            .any(|r| r["rule"] == "active_esp" && r["fired"] == false)
    );
    assert!(rules.iter().all(|r| r.get("cdc").is_none()), "{json}");
    Ok(())
}

#[test]
fn debug_filter_follows_settings_and_refuses_an_unknown() {
    let (_, out, _) = run_cli(
        &["debug", "filter", "sata-free", "--show-internal"],
        sample(),
    );
    assert!(out.contains("internal disks offered"), "{out}");
    assert!(out.contains("stronger confirmation"), "{out}");
    let (code, out, err) = run_cli(&["debug", "filter", "absent"], sample());
    assert_eq!(code, EXIT_RUNTIME_ERROR);
    assert!(out.is_empty() && err.contains("disk not found"), "{err}");
}

#[test]
fn hash_gives_the_sums_of_a_file_and_refuses_a_missing_one()
-> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::temp_dir().join(format!("bonk-hash-{}.iso", std::process::id()));
    std::fs::write(&file, b"abc")?;
    let path = file.display().to_string();
    let (code, out, err) = run_cli(&["hash", &path], Vec::new());
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(
        out.contains("md5     900150983cd24fb0d6963f7d28e17f72"),
        "{out}"
    );
    assert!(out.contains("can be forged"), "{out}");
    let (code, out, _) = run_cli(&["hash", "--json", &path], Vec::new());
    assert_eq!(code, 0);
    let json: Value = serde_json::from_str(&out)?;
    assert_eq!(json["size_bytes"], 3);
    assert_eq!(
        json["sha256"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(json["sha1"], "a9993e364706816aba3e25717850c26c9cd0d89d");
    std::fs::remove_file(&file)?;
    let (code, _, err) = run_cli(&["hash", &path], Vec::new());
    assert_eq!(code, 6);
    assert!(err.contains("E3001"), "{err}");
    Ok(())
}
