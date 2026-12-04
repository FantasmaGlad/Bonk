#![allow(clippy::too_many_lines, reason = "a scenario test reads in one piece")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use bonk_core::partition::testing::{ESP, LINUX, gpt_image};

mod common;

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Result<Self, std::io::Error> {
        let path = std::env::temp_dir().join(format!("bonk-e2e-{}-{label}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bonk(args: &[&str]) -> Result<Output, std::io::Error> {
    Command::new(env!("CARGO_BIN_EXE_bonk")).args(args).output()
}

fn image(len: usize) -> Vec<u8> {
    let mut data: Vec<u8> = (0..len).map(|i| (i * 7 % 253) as u8).collect();
    if len >= 512 {
        data[446..510].fill(0);
        data[510] = 0x55;
        data[511] = 0xAA;
    }
    data
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn verify(target: &Path, source: &Path) -> Result<Output, std::io::Error> {
    bonk(&[
        "verify",
        "--simulate",
        &file_path(target),
        &file_path(source),
        "--progress",
        "none",
    ])
}

fn file_path(p: &Path) -> String {
    p.display().to_string()
}

#[test]
fn simulated_write_of_a_raw_image_then_verify() -> TestResult {
    let dir = TempDir::new("raw")?;
    let (source, target) = (dir.file("src.img"), dir.file("out.img"));
    let data = image(3 * 1024 * 1024 + 123);
    fs::write(&source, &data)?;
    let output = bonk(&[
        "write",
        "--simulate",
        &file_path(&target),
        &file_path(&source),
        "--size",
        "0x500000",
        "--yes",
        "--progress",
        "none",
    ])?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let written = fs::read(&target)?;
    assert_eq!(written.len(), 5 * 1024 * 1024);
    assert_eq!(&written[..data.len()], data.as_slice());
    assert!(written[data.len()..].iter().all(|b| *b == 0));
    let out = text(&output.stdout);
    assert!(
        out.contains("Verification: passed") && out.contains("Source:") && out.contains("(raw)"),
        "{out}"
    );

    let check = verify(&target, &source)?;
    assert_eq!(check.status.code(), Some(0), "{}", text(&check.stderr));
    let mut tampered = written;
    tampered[1000] ^= 1;
    fs::write(&target, tampered)?;
    let mismatch = verify(&target, &source)?;
    assert_eq!(mismatch.status.code(), Some(4));
    assert!(text(&mismatch.stderr).trim_end().ends_with("[E4002]"));
    Ok(())
}

#[test]
fn compressed_formats_made_by_system_tools() -> TestResult {
    let dir = TempDir::new("formats")?;
    let source = dir.file("src.img");
    let data = image(2 * 1024 * 1024 + 7);
    fs::write(&source, &data)?;
    let mut tested = 0;
    for (tool_name, extension) in [("gzip", "gz"), ("xz", "xz"), ("zstd", "zst")] {
        if !common::tool_available(tool_name) {
            continue;
        }
        let packed = dir.file(&format!("src.img.{extension}"));
        let status = Command::new(tool_name)
            .args(["-k", "-f", "-q", &file_path(&source)])
            .status()?;
        assert!(status.success(), "{tool_name}");
        let target = dir.file(&format!("out-{extension}.img"));
        let output = bonk(&[
            "write",
            "--simulate",
            &file_path(&target),
            &file_path(&packed),
            "--size",
            "4194304",
            "--yes",
            "--progress",
            "none",
            "--json",
        ])?;
        assert_eq!(
            output.status.code(),
            Some(0),
            "{tool_name} : {}",
            text(&output.stderr)
        );
        let json: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(
            json["source"]["format"],
            match extension {
                "gz" => "gzip",
                "zst" => "zstd",
                _ => "xz",
            }
        );
        assert_eq!(json["write"]["bytes"], data.len());
        assert_eq!(
            &fs::read(&target)?[..data.len()],
            data.as_slice(),
            "{tool_name}"
        );
        tested += 1;
    }
    eprintln!("{tested} compressed format(s) tried");
    // gzip is part of every system the tests run on: none at all means the loop proved nothing.
    assert!(tested > 0, "no compression tool found");
    Ok(())
}

/// A refused write leaves the target untouched: (label, extra arguments, exit code, error code).
const REFUSALS: [(&str, &[&str], i32, &str); 3] = [
    ("without --yes", &["--size", "2097152"], 2, "[E2004]"),
    (
        "target too small",
        &["--size", "524288", "--yes"],
        6,
        "[E3003]",
    ),
    ("missing source", &["--yes"], 6, "[E3001]"),
];

#[test]
fn command_line_safeguards() -> TestResult {
    for (cases, extra, code, error) in REFUSALS {
        let dir = TempDir::new("safeguards")?;
        let (source, target) = (dir.file("src.img"), dir.file("out.img"));
        fs::write(&source, image(1 << 20))?;
        let source = if cases == "missing source" {
            "/does/not/exist.img".to_owned()
        } else {
            file_path(&source)
        };
        let mut args = vec!["write", "--simulate"];
        let c = file_path(&target);
        args.extend([c.as_str(), source.as_str()]);
        args.extend(extra);
        let output = bonk(&args)?;
        assert_eq!(output.status.code(), Some(code), "{cases}");
        assert!(text(&output.stderr).trim_end().ends_with(error), "{cases}");
        assert!(!target.exists(), "{cases}");
    }
    Ok(())
}

#[test]
fn dry_run_writes_nothing_and_confirmed_write_writes_everything() -> TestResult {
    let dir = TempDir::new("plan")?;
    let (source, target) = (dir.file("src.img"), dir.file("out.img"));
    fs::write(&source, image(1 << 20))?;
    let (s, c) = (file_path(&source), file_path(&target));
    let output = bonk(&[
        "write",
        "--simulate",
        &c,
        &s,
        "--size",
        "2097152",
        "--dry-run",
        "--json",
    ])?;
    assert_eq!(output.status.code(), Some(0));
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(plan["event"], "plan");
    assert_eq!(plan["steps"][0], "write");
    assert!(!target.exists());
    let output = bonk(&["write", "--simulate", &c, &s, "--yes"])?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(fs::metadata(&target)?.len(), 1 << 20);
    Ok(())
}

#[test]
fn bzip2_image_and_disk_named_by_path_are_refused() -> TestResult {
    let dir = TempDir::new("refusal")?;
    let (source, bz) = (dir.file("src.img"), dir.file("src.bz2"));
    fs::write(&source, image(1 << 20))?;
    fs::write(&bz, b"BZh91AY&SYxxxxxxxxxxxxxxxx")?;
    let output = bonk(&[
        "write",
        "--simulate",
        &file_path(&dir.file("o2.img")),
        &file_path(&bz),
        "--size",
        "1048576",
        "--yes",
    ])?;
    assert_eq!(output.status.code(), Some(6));
    let err = text(&output.stderr);
    assert!(
        err.contains("decompress the image") && err.trim_end().ends_with("[E3002]"),
        "{err}"
    );
    let output = bonk(&["write", "/dev/sda", &file_path(&source), "--yes"])?;
    assert_ne!(output.status.code(), Some(0));
    Ok(())
}

#[test]
fn json_progress_then_result() -> TestResult {
    let dir = TempDir::new("progress")?;
    let (source, target) = (dir.file("src.img"), dir.file("out.img"));
    fs::write(&source, image(9 << 20))?;
    let output = bonk(&[
        "write",
        "--simulate",
        &file_path(&target),
        &file_path(&source),
        "--yes",
        "--progress",
        "json",
    ])?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let lines: Vec<serde_json::Value> = text(&output.stdout)
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let (last, progress) = lines.split_last().ok_or("no line")?;
    assert_eq!(last["event"], "result");
    assert!(progress.len() >= 5, "{} events", progress.len());
    assert!(
        progress
            .iter()
            .all(|e| e["event"] == "progress" && e["schema_version"] == 1)
    );
    Ok(())
}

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
    let dir = TempDir::new("trace")?;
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
    let dir = TempDir::new("trace-debug")?;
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

#[test]
fn gpt_repair_after_writing_to_larger_media() -> TestResult {
    let dir = TempDir::new("gpt")?;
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
    let dir = TempDir::new("gpt-raw")?;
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

fn source_gpt(dir: &TempDir) -> Result<PathBuf, std::io::Error> {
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

#[test]
fn schemas_describe_write_results() -> TestResult {
    for name in ["write", "write-plan", "verify", "repair-gpt", "progress"] {
        let output = bonk(&["schema", name])?;
        assert_eq!(output.status.code(), Some(0), "{name}");
        let schema: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(schema["type"], "object", "{name}");
    }
    Ok(())
}

#[test]
fn wrong_hash_refuses_the_image_before_creating_the_target() -> TestResult {
    let folder = TempDir::new("wrong-hash")?;
    let source = folder.file("image.img");
    std::fs::write(&source, image(1 << 20))?;
    let target = folder.file("key.img");
    let wrong_sha = "0".repeat(64);
    let output = bonk(&[
        "write",
        "--simulate",
        &file_path(&target),
        &file_path(&source),
        "--sha256",
        &wrong_sha,
        "--yes",
        "--progress",
        "none",
    ])?;
    assert_eq!(output.status.code(), Some(6));
    assert!(text(&output.stderr).contains("[E3005]"), "{output:?}");
    assert!(!target.exists(), "nothing must have been touched");
    Ok(())
}

#[test]
fn right_hash_is_accepted_and_announced() -> TestResult {
    let folder = TempDir::new("right-hash")?;
    let source = folder.file("image.img");
    std::fs::write(&source, image(1 << 20))?;
    // Hash from a first unchecked write: the path under test is the checked one.
    let first = bonk(&[
        "write",
        "--simulate",
        &file_path(&folder.file("first.img")),
        &file_path(&source),
        "--yes",
        "--json",
        "--progress",
        "none",
    ])?;
    let result: serde_json::Value = serde_json::from_slice(&first.stdout)?;
    let sha = result["write"]["sha256"]
        .as_str()
        .ok_or("hash missing")?
        .to_owned();
    let target = folder.file("key.img");
    let output = bonk(&[
        "write",
        "--simulate",
        &file_path(&target),
        &file_path(&source),
        "--sha256",
        &sha.to_uppercase(),
        "--yes",
        "--progress",
        "none",
    ])?;
    assert!(output.status.success(), "{output:?}");
    assert!(text(&output.stdout).contains("File hash: matches"));
    Ok(())
}

#[test]
fn malformed_hash_is_a_usage_error() -> TestResult {
    let folder = TempDir::new("hash-form")?;
    let source = folder.file("image.img");
    std::fs::write(&source, image(4096))?;
    let output = bonk(&[
        "write",
        "--simulate",
        &file_path(&folder.file("key.img")),
        &file_path(&source),
        "--sha256",
        "abc",
        "--yes",
    ])?;
    assert_eq!(output.status.code(), Some(2));
    Ok(())
}

fn boot_less_data() -> Vec<u8> {
    vec![0x5A; 1 << 16]
}

#[test]
fn data_without_boot_code_is_refused_except_in_raw_mode() -> TestResult {
    let folder = TempDir::new("no-boot-code")?;
    let source = folder.file("image.iso");
    std::fs::write(&source, boot_less_data())?;
    let target = folder.file("key.img");
    let run = |mode: &str| {
        bonk(&[
            "write",
            "--simulate",
            &file_path(&target),
            &file_path(&source),
            "--mode",
            mode,
            "--yes",
            "--progress",
            "none",
        ])
    };
    let refusal = run("auto")?;
    assert_eq!(refusal.status.code(), Some(6));
    assert!(text(&refusal.stderr).contains("[E3006]"), "{refusal:?}");
    assert!(!target.exists());
    assert!(run("raw")?.status.success());
    assert_eq!(std::fs::read(&target)?, boot_less_data());
    Ok(())
}

#[test]
fn truncated_image_is_refused_even_on_larger_media() -> TestResult {
    let folder = TempDir::new("truncated")?;
    let mut data = image(1 << 20);
    let primary = 16 * 2048;
    data[primary] = 1;
    data[primary + 1..primary + 6].copy_from_slice(b"CD001");
    data[primary + 80..primary + 84].copy_from_slice(&8192u32.to_le_bytes());
    data[primary + 128..primary + 130].copy_from_slice(&2048u16.to_le_bytes());
    let source = folder.file("cut.iso");
    std::fs::write(&source, &data)?;
    let target = folder.file("key.img");
    let output = bonk(&[
        "write",
        "--simulate",
        &file_path(&target),
        &file_path(&source),
        "--size",
        "67108864",
        "--yes",
        "--progress",
        "none",
    ])?;
    assert_eq!(output.status.code(), Some(6));
    assert!(text(&output.stderr).contains("[E3007]"), "{output:?}");
    assert!(!target.exists());
    Ok(())
}
