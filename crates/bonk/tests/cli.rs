#![allow(clippy::too_many_lines, reason = "a scenario test reads in one piece")]

use std::process::Command;

mod common;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn bonk() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bonk"))
}

#[test]
fn version_shows_the_package_number() -> TestResult {
    let output = bonk().arg("--version").output()?;
    common::assert_code(&output, 0);
    let text = String::from_utf8(output.stdout)?;
    assert_eq!(text.trim(), format!("bonk {}", env!("CARGO_PKG_VERSION")));
    Ok(())
}

#[test]
fn help_succeeds_and_starts_with_the_tool_description() -> TestResult {
    let output = bonk().arg("--help").output()?;
    common::assert_code(&output, 0);
    let text = String::from_utf8(output.stdout)?;
    assert_eq!(
        text.lines().next(),
        Some("Create bootable media (USB drives and external disks)")
    );
    Ok(())
}

#[cfg(all(feature = "gui", unix, not(target_os = "macos")))]
#[test]
fn no_argument_and_no_display_points_to_the_command_line() -> TestResult {
    let output = bonk()
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .output()?;
    common::assert_code(&output, 1);
    let error = String::from_utf8(output.stderr)?;
    assert!(
        error.starts_with("bonk: error: could not open the graphical interface"),
        "{error}"
    );
    assert!(error.contains("bonk --help"), "{error}");
    assert!(!error.contains("panicked"), "{error}");
    Ok(())
}

#[test]
fn unknown_option_is_a_usage_error() -> TestResult {
    let output = bonk().arg("--unknown").output()?;
    common::assert_code(&output, 2);
    Ok(())
}

#[test]
fn list_help_describes_the_options() -> TestResult {
    let output = bonk().args(["list", "--help"]).output()?;
    common::assert_code(&output, 0);
    let text = String::from_utf8(output.stdout)?;
    for option in ["--json", "--all", "--show-internal", "--allow-virtual"] {
        assert!(
            text.contains(option),
            "{option} missing from the help:\n{text}"
        );
    }
    Ok(())
}

#[test]
fn list_json_succeeds_or_fails_cleanly() -> TestResult {
    let output = bonk().args(["list", "--json", "--all"]).output()?;
    match output.status.code() {
        Some(0) => {
            let text = String::from_utf8(output.stdout)?;
            assert!(text.trim_start().starts_with('{'), "{text}");
            assert!(text.contains("\"schema_version\": 1"), "{text}");
            assert!(output.stderr.is_empty());
        }
        Some(1) => {
            assert!(output.stdout.is_empty());
            let error = String::from_utf8(output.stderr)?;
            assert!(error.starts_with("bonk: error: "), "{error}");
        }
        other => panic!("unexpected exit code: {other:?}"),
    }
    Ok(())
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn runner_system_disk_is_forbidden() -> TestResult {
    let output = bonk().args(["list", "--all", "--json"]).output()?;
    common::assert_code(&output, 0);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let disks = report["disks"].as_array().ok_or("disks")?;
    let system: Vec<_> = disks
        .iter()
        .filter(|d| {
            d["partitions"]
                .as_array()
                .is_some_and(|parts| parts.iter().any(|p| p["is_system_volume"] == true))
        })
        .collect();
    assert!(!system.is_empty(), "{report}");
    assert!(
        system
            .iter()
            .all(|disk| disk["eligibility"]["verdict"] == "excluded"),
        "{report}"
    );
    let sources = bonk().args(["debug", "sources", "--json"]).output()?;
    common::assert_code(&sources, 0);
    assert!(String::from_utf8(sources.stdout)?.contains(":facts"));
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
#[test]
fn list_outside_linux_fails_with_a_clear_message() -> TestResult {
    let output = bonk().arg("list").output()?;
    common::assert_code(&output, 1);
    let error = String::from_utf8(output.stderr)?;
    assert!(error.contains("not available yet"), "{error}");
    Ok(())
}

#[test]
fn debug_sources_json_succeeds_or_fails_cleanly() -> TestResult {
    let output = bonk().args(["debug", "sources", "--json"]).output()?;
    match output.status.code() {
        Some(0) => {
            let text = String::from_utf8(output.stdout)?;
            assert!(text.contains("\"schema_version\": 1"), "{text}");
            assert!(text.contains("\"reads\""), "{text}");
        }
        Some(1) => {
            let error = String::from_utf8(output.stderr)?;
            assert!(error.starts_with("bonk: error: "), "{error}");
        }
        other => panic!("unexpected exit code: {other:?}"),
    }
    Ok(())
}

#[test]
fn log_goes_to_stderr_and_output_stays_json() -> TestResult {
    let output = bonk()
        .args(["-vv", "--log-format", "json", "diagnose"])
        .output()?;
    common::assert_code(&output, 0);
    let report = String::from_utf8(output.stdout)?;
    assert!(
        report.trim_start().starts_with('{') && report.contains("\"schema_version\""),
        "{report}"
    );
    let journal = String::from_utf8(output.stderr)?;
    let lines: Vec<&str> = journal.lines().collect();
    assert!(!lines.is_empty());
    for line in &lines {
        assert!(
            line.starts_with("{\"component\"") && line.ends_with('}'),
            "{line}"
        );
        assert!(
            line.contains("\"session\"") && line.contains("\"ts\""),
            "{line}"
        );
    }
    Ok(())
}

/// Under a virtual display (Xvfb) wgpu may panic ("incompatible window kind") instead of switching to
/// software rendering: Bonk then relaunches with `tiny-skia`, and the window stays open until `timeout` stops
/// it (code 124), without a panic. When wgpu succeeds (software driver present), only opening without a panic
/// is checked. Skipped outside CI if `xvfb-run` or `timeout` is missing; in CI their absence fails the test.
#[cfg(all(unix, not(target_os = "macos")))]
#[cfg(feature = "gui")]
#[test]
fn under_a_virtual_display_rendering_falls_back_to_software() -> TestResult {
    // Without an X server `bonk` does not even start and the test would say nothing of the fallback: skipped
    // outside CI, failed in CI (`common::decide`).
    if !common::virtual_display_available() {
        return Ok(());
    }
    // An auth file of our own: without one, xvfb-run makes a temporary directory and exits 5 when removing it
    // races the display, whatever the command did.
    let authorization = std::env::temp_dir().join(format!("bonk-xvfb-{}.auth", std::process::id()));
    let output = Command::new("xvfb-run")
        .arg("-f")
        .arg(&authorization)
        .args(["-a", "-s", "-screen 0 1280x800x24", "timeout", "6"])
        .arg(env!("CARGO_BIN_EXE_bonk"))
        .arg("-v")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env_remove("XDG_SESSION_TYPE")
        .env_remove("ICED_BACKEND")
        .env_remove("BONK_RENDER_FALLBACK")
        .output()?;
    let _ = std::fs::remove_file(&authorization);
    // Depending on the distribution `xvfb-run` sends the command's stderr to its stdout (`2>&1` in the Debian
    // script): the log is read from both streams.
    let journal = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        output.status.code(),
        Some(124),
        "status: {:?}\n{journal}",
        output.status,
    );
    assert!(!journal.contains("thread 'main' panicked"), "{journal}");
    // The fallback only happens if wgpu panics: on the maintainer's machine under Xvfb it does, not on the CI
    // runner, where a software driver (llvmpipe) lets wgpu succeed. When the window panics the fallback is
    // required; otherwise the test only ensures it opens without a panic.
    if journal.contains("window panicked") {
        assert!(
            journal.contains("restarting with the software renderer"),
            "{journal}"
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn replayed_capture_gives_the_same_verdicts() -> TestResult {
    let folder = std::env::temp_dir().join(format!("bonk-capture-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let capture = folder.join("capture.json");
    let output = bonk()
        .args(["diagnose", "--capture", "--output"])
        .arg(&capture)
        .output()?;
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let direct = bonk().args(["list", "--all", "--json"]).output()?;
    if direct.status.code() != Some(0) {
        eprintln!("enumeration impossible here: test skipped");
        std::fs::remove_dir_all(&folder)?;
        return Ok(());
    }
    let replayed = bonk()
        .arg("--fixture")
        .arg(&capture)
        .args(["list", "--all", "--json"])
        .output()?;
    assert_eq!(
        replayed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&replayed.stderr)
    );
    let (a, b) = (verdicts(&direct.stdout)?, verdicts(&replayed.stdout)?);
    assert!(!a.is_empty());
    assert_eq!(a, b, "the replayed capture differs from the direct read");
    let direct_json: serde_json::Value = serde_json::from_slice(&direct.stdout)?;
    without_secret(&std::fs::read_to_string(&capture)?, &direct_json);
    replay_without_write(&capture, &direct_json, &folder)?;
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}

#[cfg(target_os = "linux")]
type Verdict = (String, String, String, String);

#[cfg(target_os = "linux")]
fn verdicts(bytes: &[u8]) -> Result<Vec<Verdict>, serde_json::Error> {
    let json: serde_json::Value = serde_json::from_slice(bytes)?;
    Ok(json["disks"].as_array().map_or(vec![], |d| {
        d.iter()
            .map(|x| {
                (
                    x["path"].to_string(),
                    x["bus"].to_string(),
                    x["kind"].to_string(),
                    x["eligibility"]["verdict"].to_string(),
                )
            })
            .collect()
    }))
}

#[cfg(target_os = "linux")]
fn without_secret(capture: &str, direct: &serde_json::Value) {
    for disk in direct["disks"].as_array().into_iter().flatten() {
        if let Some(serial) = disk["serial"].as_str().filter(|s| s.len() >= 6) {
            assert!(!capture.contains(serial), "serial number in the capture");
        }
    }
    if let Ok(user) = std::env::var("USER").map(|u| format!("/{u}/"))
        && user.len() > 4
    {
        assert!(!capture.contains(&user), "user name in the capture");
    }
}

#[cfg(target_os = "linux")]
fn replay_without_write(
    capture: &std::path::Path,
    direct: &serde_json::Value,
    folder: &std::path::Path,
) -> TestResult {
    let id = direct["disks"][0]["id"].as_str().unwrap_or("x").to_owned();
    let refusal = bonk()
        .arg("--fixture")
        .arg(capture)
        .args(["write", &id, "/dev/null", "--yes"])
        .output()?;
    common::assert_code(&refusal, 2);
    assert!(
        String::from_utf8_lossy(&refusal.stderr)
            .trim_end()
            .ends_with("[E5005]")
    );
    let sources = bonk()
        .arg("--fixture")
        .arg(capture)
        .args(["debug", "sources"])
        .output()?;
    common::assert_code(&sources, 2);
    let fake = folder.join("fake.json");
    std::fs::write(&fake, "{}")?;
    let invalid = bonk().arg("--fixture").arg(&fake).arg("list").output()?;
    common::assert_code(&invalid, 2);
    Ok(())
}

#[test]
fn fixture_refuses_raw_disk_reads() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::temp_dir().join(format!("bonk-fixture-raw-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let capture = folder.join("capture.json");
    std::fs::write(
        &capture,
        r#"{"reads":[{"path":"/proc/swaps","kind":"file","ok":true,"bytes":3,"error":null,"micros":1,"content":"x\n"}]}"#,
    )?;
    let image = folder.join("image.img");
    std::fs::write(&image, vec![0u8; 4096])?;
    for action in ["layout", "hexdump"] {
        for target in ["/dev/sda", "usb-a-key"] {
            let refusal = bonk()
                .arg("--fixture")
                .arg(&capture)
                .args(["debug", action, target])
                .output()?;
            assert_eq!(refusal.status.code(), Some(2), "{action} {target}");
            assert!(String::from_utf8_lossy(&refusal.stderr).contains("--fixture"));
        }
        let allowed = bonk()
            .arg("--fixture")
            .arg(&capture)
            .args(["debug", action])
            .arg(&image)
            .output()?;
        assert!(
            allowed.status.success(),
            "{action} : {}",
            String::from_utf8_lossy(&allowed.stderr)
        );
    }
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}

#[test]
fn fixture_refuses_the_service() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::temp_dir().join(format!("bonk-fixture-serve-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let capture = folder.join("capture.json");
    std::fs::write(
        &capture,
        r#"{"reads":[{"path":"/proc/swaps","kind":"file","ok":true,"bytes":3,"error":null,"micros":1,"content":"x\n"}]}"#,
    )?;
    let refusal = bonk()
        .arg("--fixture")
        .arg(&capture)
        .arg("serve")
        .output()?;
    common::assert_code(&refusal, 2);
    let error = String::from_utf8_lossy(&refusal.stderr);
    assert!(error.contains("--fixture"), "{error}");
    assert!(error.trim_end().ends_with("[E5005]"), "{error}");
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}

#[test]
fn no_gui_shows_help_and_never_opens_the_window() -> Result<(), Box<dyn std::error::Error>> {
    let alone = bonk().env("DISPLAY", ":0").arg("--no-gui").output()?;
    common::assert_code(&alone, 2);
    assert!(String::from_utf8_lossy(&alone.stderr).contains("Usage"));
    let contradiction = bonk().args(["--no-gui", "gui"]).output()?;
    common::assert_code(&contradiction, 2);
    let command = bonk().args(["--no-gui", "explain", "E2001"]).output()?;
    common::assert_code(&command, 0);
    Ok(())
}

/// Colours forced by the environment: only the option can remove them then.
fn colored_help(options: &[&str]) -> Result<String, std::io::Error> {
    let output = Command::new(env!("CARGO_BIN_EXE_bonk"))
        .args(options)
        .arg("--help")
        .env("CLICOLOR_FORCE", "1")
        .env_remove("NO_COLOR")
        .output()?;
    assert!(output.status.success());
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[test]
fn no_color_removes_colors_from_help() -> Result<(), std::io::Error> {
    assert!(colored_help(&[])?.contains('\u{1b}'));
    assert!(!colored_help(&["--no-color"])?.contains('\u{1b}'));
    Ok(())
}

#[test]
fn quiet_refuses_verbose_and_silences_warnings() -> Result<(), std::io::Error> {
    let refusal = Command::new(env!("CARGO_BIN_EXE_bonk"))
        .args(["--quiet", "-v", "explain"])
        .output()?;
    assert_eq!(refusal.status.code(), Some(2));

    let folder = std::env::temp_dir().join(format!("bonk-quiet-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let config = folder.join("config.json");
    std::fs::write(&config, "{ broken")?;
    let run = |options: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_bonk"))
            .args(options)
            .env("BONK_CONFIG", &config)
            .env_remove("BONK_LOG")
            .output()
    };
    let verbose = run(&["explain", "E1003"])?;
    assert!(String::from_utf8_lossy(&verbose.stderr).contains("configuration unreadable"));
    let quiet = run(&["--quiet", "explain", "E1003"])?;
    assert!(quiet.stderr.is_empty(), "{:?}", quiet.stderr);
    assert!(String::from_utf8_lossy(&quiet.stdout).contains("E1003"));
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}
