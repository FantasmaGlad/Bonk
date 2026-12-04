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
