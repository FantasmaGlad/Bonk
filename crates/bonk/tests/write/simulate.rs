use super::*;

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
    for (tool_name, extension) in [
        ("gzip", "gz"),
        ("xz", "xz"),
        ("zstd", "zst"),
        ("bzip2", "bz2"),
    ] {
        if !support::tool_available(tool_name) {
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
                "bz2" => "bzip2",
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

#[test]
fn image_named_in_a_solid_7z_archive() -> TestResult {
    let dir = TempDir::new("sevenzip")?;
    let (archive, target) = (dir.file("images.7z"), dir.file("out.img"));
    fs::write(
        &archive,
        include_bytes!("../../../bonk-core/src/codec/sevenzip/fixtures/solid.7z"),
    )?;
    let (a, t) = (file_path(&archive), file_path(&target));
    let mut args = vec![
        "write",
        "--simulate",
        &t,
        &a,
        "--mode",
        "raw",
        "--size",
        "1048576",
        "--yes",
        "--progress",
        "none",
        "--json",
    ];
    let refused = bonk(&args)?;
    let err = text(&refused.stderr);
    assert!(
        err.contains("several files, name the image among") && err.trim_end().ends_with("[E3002]"),
        "{err}"
    );
    args.extend(["--entry", "second.img"]);
    let output = bonk(&args)?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(json["source"]["format"], "7z");
    assert_eq!(json["write"]["bytes"], 30_000);
    let expected: Vec<u8> = (0..30_000)
        .map(|i| ((i / 64 % 7) * 3 + i % 3 + 1) as u8)
        .collect();
    assert_eq!(&fs::read(&target)?[..expected.len()], expected.as_slice());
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
