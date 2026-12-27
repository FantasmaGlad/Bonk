// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

// Each test crate uses only part of these helpers.
#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;

pub fn in_ci() -> bool {
    std::env::var_os("CI").is_some()
}

fn installed(name: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {name}")])
        .output()
        .is_ok_and(|s| s.status.success())
}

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

pub fn tool_available(name: &str) -> bool {
    decide(name, installed(name), in_ci())
}

pub fn virtual_display_available() -> bool {
    if !tool_available("xvfb-run") || !tool_available("timeout") {
        return false;
    }
    let started = Command::new("xvfb-run")
        .args(["-a", "true"])
        .output()
        .is_ok_and(|s| s.status.success());
    decide("an X server under xvfb-run", started, in_ci())
}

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

pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn path(label: &str) -> Self {
        Self(std::env::temp_dir().join(format!("bonk-test-{}-{label}", std::process::id())))
    }

    pub fn dir(label: &str) -> Result<Self, std::io::Error> {
        let dir = Self::path(label);
        let _ = std::fs::remove_dir_all(&dir.0);
        std::fs::create_dir_all(&dir.0)?;
        Ok(dir)
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn file_arg(&self, name: &str) -> String {
        self.file(name).display().to_string()
    }

    pub fn arg(&self) -> &str {
        self.0.to_str().unwrap_or_default()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
