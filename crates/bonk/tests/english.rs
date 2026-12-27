// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::process::Command;

const COMMANDS: &[&[&str]] = &[
    &["--help"],
    &["disk", "--help"],
    &["disk", "list", "--help"],
    &["disk", "info", "--help"],
    &["disk", "write", "--help"],
    &["disk", "verify", "--help"],
    &["disk", "repair-gpt", "--help"],
    &["catalog", "--help"],
    &["catalog", "list", "--help"],
    &[
        "catalog",
        "list",
        "--catalog-url",
        "http://127.0.0.1:1/",
        "--cache-dir",
        "missing-cache",
    ],
    &[
        "write",
        "x",
        "--image",
        "missing",
        "--catalog-url",
        "http://127.0.0.1:1/",
        "--cache-dir",
        "missing-cache",
    ],
    &["list", "--proxy", "http://127.0.0.1:1"],
    &["cache", "--help"],
    &["cache", "list", "--help"],
    &["cache", "clean", "--help"],
    &["list", "--help"],
    &["info", "--help"],
    &["write", "--help"],
    &["verify", "--help"],
    &["repair-gpt", "--help"],
    &["format", "--help"],
    &["capabilities", "--help"],
    &["diagnose", "--help"],
    &["debug", "--help"],
    &["debug", "sources", "--help"],
    &["debug", "filter", "--help"],
    &["debug", "layout", "--help"],
    &["debug", "hexdump", "--help"],
    &["explain", "--help"],
    &["licenses", "--help"],
    &["config", "--help"],
    &["config", "list", "--help"],
    &["config", "get", "--help"],
    &["config", "set", "--help"],
    &["config", "reset", "--help"],
    &["schema", "--help"],
    &["completions", "--help"],
    &["serve", "--help"],
    &["gui", "--help"],
    &["--no-gui"],
    &["explain"],
    &["capabilities"],
    &["config", "list"],
    &["info", "missing-disk"],
    &["config", "get", "missing-setting"],
    &["explain", "E9999"],
    &["schema", "missing-schema"],
    &["write", "missing-image.iso", "missing-disk", "--yes"],
    &["write", "--simulate", "target.img", "missing-image.iso"],
    &["debug", "hexdump", "missing-image.bin"],
    &["debug", "layout", "missing-image.bin"],
];

const WORDS: &[&str] = &[
    "le",
    "la",
    "les",
    "un",
    "une",
    "des",
    "du",
    "de",
    "et",
    "ou",
    "sans",
    "avec",
    "pour",
    "dans",
    "sur",
    "aucun",
    "aucune",
    "disque",
    "disques",
    "fichier",
    "octets",
    "cible",
    "erreur",
    "introuvable",
    "inconnu",
    "inconnue",
    "oui",
    "non",
];

fn french_line(text: &str) -> Option<String> {
    for line in text.lines() {
        if !line.is_ascii() {
            return Some(line.to_owned());
        }
        let lowercase = line.to_lowercase();
        let words: Vec<&str> = lowercase
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .collect();
        if WORDS.iter().any(|m| words.contains(m)) {
            return Some(line.to_owned());
        }
    }
    None
}

#[test]
fn every_output_is_in_english() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::temp_dir().join(format!("bonk-english-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let mut faults = Vec::new();
    for arguments in COMMANDS {
        let output = Command::new(env!("CARGO_BIN_EXE_bonk"))
            .args(*arguments)
            .current_dir(&folder)
            .env("BONK_CONFIG", folder.join("config.json"))
            .output()?;
        for stream in [&output.stdout, &output.stderr] {
            if let Some(line) = french_line(&String::from_utf8_lossy(stream)) {
                faults.push(format!("bonk {} : {line}", arguments.join(" ")));
            }
        }
    }
    let names = Command::new(env!("CARGO_BIN_EXE_bonk"))
        .arg("schema")
        .output()?;
    let names = String::from_utf8_lossy(&names.stdout).into_owned();
    assert!(names.lines().count() > 10, "{names}");
    for name in names.lines() {
        let output = Command::new(env!("CARGO_BIN_EXE_bonk"))
            .args(["schema", name])
            .output()?;
        if let Some(line) = french_line(&String::from_utf8_lossy(&output.stdout)) {
            faults.push(format!("bonk schema {name} : {line}"));
        }
    }
    std::fs::remove_dir_all(&folder)?;
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    Ok(())
}

#[test]
fn detector_recognizes_french() {
    assert!(french_line("Liste les disques").is_some());
    assert!(french_line("write failed: voilà").is_some());
    assert!(french_line("List the disks Bonk can write").is_none());
}
