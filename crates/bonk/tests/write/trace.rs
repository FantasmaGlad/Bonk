// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn write_trace(target: &Path, source: &Path, trace: &str) -> Result<Output, std::io::Error> {
    bonk(&[
        "-vv",
        "--log-format",
        "json",
        "write",
        "--simulate",
        &file_path(target),
        &file_path(source),
        "--yes",
        "--progress",
        "none",
        trace,
    ])
}

#[test]
fn trace_io_logs_accesses_without_the_data() -> TestResult {
    let dir = Scratch::dir("trace")?;
    let (source, target) = (dir.file("src.img"), dir.file("out.img"));
    fs::write(&source, image(1 << 20))?;
    let output = write_trace(&target, &source, "--trace-io")?;
    assert_eq!(output.status.code(), Some(0));
    let journal = text(&output.stderr);
    let accesses: Vec<serde_json::Value> = journal
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|e| e["target"] == "bonk_core::trace")
        .collect();
    assert!(
        accesses
            .iter()
            .any(|e| e["fields"]["op"] == "write" && e["fields"]["offset"] == 0),
        "{journal}"
    );
    assert!(accesses.iter().any(|e| e["fields"]["op"] == "read"));
    assert!(
        accesses
            .iter()
            .all(|e| e["fields"]["crc32"].is_string() && e["fields"]["micros"].is_number())
    );
    assert!(accesses.iter().all(|e| e["fields"]["head"] == ""));
    let with_data = write_trace(&dir.file("o2.img"), &source, "--trace-io=data")?;
    assert!(
        text(&with_data.stderr).contains("\"head\":\"00070e151c23"),
        "image start expected"
    );
    Ok(())
}

#[test]
fn trace_io_also_follows_debug_reads() -> TestResult {
    let dir = Scratch::dir("trace-debug")?;
    let source = dir.file("src.img");
    fs::write(&source, image(1 << 20))?;
    for command in [&["debug", "hexdump"][..], &["debug", "layout"][..]] {
        let mut args = vec!["-vv", "--log-format", "json"];
        args.extend_from_slice(command);
        let source_path = file_path(&source);
        args.extend_from_slice(&[source_path.as_str(), "--trace-io=data"]);
        let output = bonk(&args)?;
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let journal = text(&output.stderr);
        assert!(
            journal.contains("\"target\":\"bonk_core::trace\"")
                && journal.contains("\"op\":\"read\""),
            "{command:?} : {journal}"
        );
    }
    Ok(())
}
