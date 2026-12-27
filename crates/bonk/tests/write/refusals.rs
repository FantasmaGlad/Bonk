// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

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
        let dir = Scratch::dir("safeguards")?;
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
fn damaged_bzip2_image_and_disk_named_by_path_are_refused() -> TestResult {
    let dir = Scratch::dir("refusal")?;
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
        err.contains("bzip2: stream ends inside a block") && err.trim_end().ends_with("[E3004]"),
        "{err}"
    );
    let output = bonk(&["write", "/dev/sda", &file_path(&source), "--yes"])?;
    assert_ne!(output.status.code(), Some(0));
    Ok(())
}

fn boot_less_data() -> Vec<u8> {
    vec![0x5A; 1 << 16]
}

#[test]
fn data_without_boot_code_is_refused_except_in_raw_mode() -> TestResult {
    let folder = Scratch::dir("no-boot-code")?;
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
    let folder = Scratch::dir("truncated")?;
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
