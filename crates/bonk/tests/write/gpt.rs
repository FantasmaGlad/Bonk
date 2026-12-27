// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::partition::testing::{ESP, LINUX, gpt_image};

use super::*;

#[test]
fn gpt_repair_after_writing_to_larger_media() -> TestResult {
    let dir = Scratch::dir("gpt")?;
    let (source, target) = (source_gpt(&dir)?, dir.file("out.img"));
    let c = file_path(&target);
    let output = write_gpt(&target, &source, "--json")?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    assert!(
        json["gpt_repair"]["actions"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x == "backup_header_written")),
        "{json}"
    );
    assert_eq!(json["gpt_repair"]["backup_header_lba"], 8191);

    let layout = bonk(&["debug", "layout", &c, "--json"])?;
    let layout: serde_json::Value = serde_json::from_slice(&layout.stdout)?;
    let severe: Vec<&serde_json::Value> = layout["findings"].as_array().map_or(vec![], |f| {
        f.iter().filter(|x| x["severity"] != "info").collect()
    });
    assert!(severe.is_empty(), "{severe:?}");
    assert_eq!(layout["gpt"]["backup"]["read_at_lba"], 8191);
    Ok(())
}

#[test]
fn repair_gpt_repairs_a_write_made_without_repair_afterwards() -> TestResult {
    let dir = Scratch::dir("gpt-raw")?;
    let (source, brute) = (source_gpt(&dir)?, dir.file("brute.img"));
    let b = file_path(&brute);
    assert_eq!(
        write_gpt(&brute, &source, "--no-repair-gpt")?.status.code(),
        Some(0)
    );
    let plan = bonk(&["repair-gpt", "--simulate", &b, "--dry-run", "--json"])?;
    let plan: serde_json::Value = serde_json::from_slice(&plan.stdout)?;
    assert_eq!(plan["needs_repair"], true);
    assert!(text(&bonk(&["repair-gpt", "--simulate", &b])?.stderr).contains("[E2004]"));
    let repaired = bonk(&["repair-gpt", "--simulate", &b, "--yes", "--json"])?;
    assert_eq!(repaired.status.code(), Some(0));
    let repaired: serde_json::Value = serde_json::from_slice(&repaired.stdout)?;
    assert_eq!(repaired["needs_repair"], true);
    assert!(repaired["findings_after"].as_array().is_some_and(|a| {
        a.iter()
            .all(|c| c != "gpt_backup_not_at_end" && c != "gpt_backup_missing")
    }));
    let again = bonk(&["repair-gpt", "--simulate", &b, "--yes", "--json"])?;
    let again: serde_json::Value = serde_json::from_slice(&again.stdout)?;
    assert_eq!(again["needs_repair"], false);
    Ok(())
}

fn source_gpt(dir: &Scratch) -> Result<PathBuf, std::io::Error> {
    let source = dir.file("gpt.img");
    fs::write(
        &source,
        gpt_image(
            4096,
            &[(2048, 2559, ESP, "EFI"), (2560, 4000, LINUX, "root")],
        ),
    )?;
    Ok(source)
}

fn write_gpt(target: &Path, source: &Path, option: &str) -> Result<Output, std::io::Error> {
    bonk(&[
        "write",
        "--simulate",
        &file_path(target),
        &file_path(source),
        "--size",
        "4194304",
        "--yes",
        "--progress",
        "none",
        option,
    ])
}
