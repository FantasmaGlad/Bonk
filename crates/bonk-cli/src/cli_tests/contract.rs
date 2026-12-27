// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn word_splitting_like_a_shell() {
    assert_eq!(
        split_words("bonk info 'café key' --json").ok(),
        Some(vec![
            "bonk".into(),
            "info".into(),
            "café key".into(),
            "--json".into()
        ])
    );
    assert_eq!(
        split_words("bonk info 'it'\\''s'").ok(),
        Some(vec!["bonk".into(), "info".into(), "it's".into()])
    );
    assert_eq!(
        split_words("a  ''  b").ok(),
        Some(vec!["a".into(), String::new(), "b".into()])
    );
    assert!(split_words("bonk info 'open").is_err());
}

#[test]
fn valid_line_is_accepted_and_invalid_refused() {
    assert!(check_command_line("bonk list --all --show-internal").is_ok());
    assert!(check_command_line("bonk disk info usb-key").is_ok());
    assert!(check_command_line("bonk wipe --all").is_err());
    assert!(check_command_line("bonk info").is_err());
}

#[test]
fn catalog_options_are_refused_with_a_file() {
    for line in [
        "bonk write usb-key a.iso --catalog-url https://catalog.test/",
        "bonk write usb-key a.iso --anyway",
        "bonk burn sr0 a.iso --catalog-url https://catalog.test/",
        "bonk burn sr0 a.iso --cache-dir cache",
        "bonk burn sr0 a.iso --anyway",
        "bonk vault add usb-key a.iso --catalog-url https://catalog.test/",
        "bonk verify usb-key a.iso --catalog-url https://catalog.test/",
    ] {
        assert!(check_command_line(line).is_err(), "{line}");
    }
    for line in [
        "bonk write usb-key --image debian-13 --catalog-url https://catalog.test/ --anyway",
        "bonk burn sr0 --image debian-13 --catalog-url https://catalog.test/ --cache-dir cache --anyway",
        "bonk vault add usb-key --image debian-13 --catalog-url https://catalog.test/",
        "bonk vault add usb-key a.iso --cache-dir cache",
    ] {
        assert!(check_command_line(line).is_ok(), "{line}");
    }
}

#[test]
fn every_error_carries_its_code_at_the_end() {
    let (_, _, err) = run_cli(&["info", "absent"], sample());
    assert!(err.trim_end().ends_with("[E1003]"), "{err}");
    let r = run_with(&["list"], Some("gui=chatty"), sample(), Ok(()));
    assert!(r.err.trim_end().ends_with("[E5001]"), "{}", r.err);
    let r = run_with(&[], None, vec![], Err("x".to_owned()));
    assert!(r.err.trim_end().ends_with("[E5003]"), "{}", r.err);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = execute(
        ["bonk", "list"],
        &Env::default(),
        &mut out,
        &mut err,
        |_| Ok(()),
        || Err(EnumerateError::Unsupported { os: "test" }),
        |_| Ok(()),
    );
    assert_eq!(code, 1);
    assert!(
        String::from_utf8_lossy(&err)
            .trim_end()
            .ends_with("[E1002]")
    );
}

#[test]
fn explain_gives_the_meaning_of_a_code_and_refuses_an_unknown_one() {
    let (code, out, _) = run_cli(&["explain", "E1003"], vec![]);
    assert_eq!(code, 0);
    assert!(out.starts_with("E1003: Disk not found"), "{out}");
    let (code, out, _) = run_cli(&["explain"], vec![]);
    assert_eq!(code, 0);
    assert!(out.lines().count() >= 20, "{out}");
    let (code, out, err) = run_cli(&["explain", "E9999"], vec![]);
    assert_eq!(code, EXIT_USAGE);
    assert!(out.is_empty() && err.contains("unknown code"), "{err}");
    assert!(err.trim_end().ends_with("[E0001]"), "{err}");
}

#[test]
fn explain_names_freebsd_among_the_hosts_that_detect_disks() {
    let (code, out, _) = run_cli(&["explain", "E1002"], vec![]);
    assert_eq!(code, 0);
    assert!(
        out.contains("Use a Linux, FreeBSD, Windows or macOS host"),
        "{out}"
    );
}

#[test]
fn schema_lists_and_describes() -> Result<(), serde_json::Error> {
    let (code, out, _) = run_cli(&["schema"], vec![]);
    assert_eq!(code, 0);
    assert!(out.lines().any(|l| l == "list") && out.lines().any(|l| l == "debug-layout"));
    let (code, out, _) = run_cli(&["schema", "list"], vec![]);
    assert_eq!(code, 0);
    let json: Value = serde_json::from_str(&out)?;
    assert_eq!(json["type"], "object");
    let (code, _, err) = run_cli(&["schema", "unknown"], vec![]);
    assert_eq!(code, EXIT_USAGE);
    assert!(
        err.contains("schemas:") && err.trim_end().ends_with("[E0001]"),
        "{err}"
    );
    Ok(())
}

#[test]
fn json_output_matches_its_schema() -> Result<(), serde_json::Error> {
    let (_, out, _) = run_cli(&["list", "--json", "--all"], sample());
    let real: Value = serde_json::from_str(&out)?;
    let (_, schema, _) = run_cli(&["schema", "list"], vec![]);
    let schema: Value = serde_json::from_str(&schema)?;
    let props = schema["properties"]
        .as_object()
        .map(|p| p.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    let mut keys: Vec<String> = real
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    keys.sort();
    let mut props = props;
    props.sort();
    assert_eq!(keys, props);
    Ok(())
}

#[test]
fn completions_for_each_shell() {
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let (code, out, err) = run_cli(&["completions", shell], vec![]);
        assert_eq!(code, 0, "{shell} : {err}");
        assert!(out.contains("bonk") && out.contains("diagnose"), "{shell}");
    }
    let (code, _, _) = run_cli(&["completions", "tcsh"], vec![]);
    assert_eq!(code, EXIT_USAGE);
}
