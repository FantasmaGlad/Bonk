#![allow(dead_code)]

use std::process::Command;

/// GitHub Actions and most others set `CI`.
pub fn en_ci() -> bool {
    std::env::var_os("CI").is_some()
}

fn installed(name: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {name}")])
        .output()
        .is_ok_and(|s| s.status.success())
}

/// Pure decision, testable without the environment: a missing tool skips the test outside CI (saying so) and
/// fails it in CI, where the runner is fixed (`ci.yml`) and a skip would pass for a check that never ran.
pub fn decide(name: &str, present: bool, ci: bool) -> bool {
    if present {
        return true;
    }
    assert!(
        !ci,
        "{name} is required in CI but missing: add it to the image or to the packages of ci.yml"
    );
    eprintln!("{name} missing: test skipped");
    false
}

/// False (with a message) outside CI when missing; panics in CI.
pub fn tool_available(name: &str) -> bool {
    decide(name, installed(name), en_ci())
}

/// An installed `xvfb-run` does not prove an X server starts (machine without `Xvfb` or `xauth`).
pub fn virtual_display_available() -> bool {
    if !tool_available("xvfb-run") || !tool_available("timeout") {
        return false;
    }
    let started = Command::new("xvfb-run")
        .args(["-a", "true"])
        .output()
        .is_ok_and(|s| s.status.success());
    decide("an X server under xvfb-run", started, en_ci())
}

/// Status, stdout and stderr of a finished process, for assertion messages: a CI failure must be readable
/// without rerunning the test.
pub fn diagnostic(output: &std::process::Output) -> String {
    format!(
        "status: {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[track_caller]
pub fn assert_code(output: &std::process::Output, expected: i32) {
    assert_eq!(
        output.status.code(),
        Some(expected),
        "{}",
        diagnostic(output)
    );
}
