// `qemu-img`, the reference for these formats, exists in CI on Linux only.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::Path;
use std::process::Command;

mod support;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const MIB: usize = 1 << 20;

/// (extension and expected format, `qemu-img convert` arguments).
const DISKS: [(&str, &[&str]); 8] = [
    ("qcow2", &["-O", "qcow2"]),
    ("qcow2", &["-O", "qcow2", "-c"]),
    (
        "qcow2",
        &["-O", "qcow2", "-c", "-o", "compression_type=zstd"],
    ),
    ("vhd", &["-O", "vpc", "-o", "subformat=dynamic"]),
    ("vhd", &["-O", "vpc", "-o", "subformat=fixed"]),
    ("vhdx", &["-O", "vhdx"]),
    ("vmdk", &["-O", "vmdk"]),
    ("vmdk", &["-O", "vmdk", "-o", "subformat=streamOptimized"]),
];

/// Data, a hole of zeros, then data again: allocated and absent blocks both occur. The first sector ends
/// as a partition table does, which a written image must hold.
fn disk() -> Vec<u8> {
    let mut data: Vec<u8> = (0..5 * MIB).map(|i| (i * 7 % 253) as u8).collect();
    data[MIB..3 * MIB].fill(0);
    data[446..510].fill(0);
    data[510..512].copy_from_slice(&[0x55, 0xAA]);
    data
}

fn run(command: &mut Command) -> TestResult {
    let output = command.output()?;
    assert!(output.status.success(), "{}", support::diagnostic(&output));
    Ok(())
}

fn written_by_bonk(packed: &Path, target: &Path, format: &str) -> TestResult {
    let output = Command::new(env!("CARGO_BIN_EXE_bonk"))
        .args(["write", "--simulate"])
        .args([target, packed])
        .args([
            "--size",
            "16777216",
            "--yes",
            "--progress",
            "none",
            "--json",
        ])
        .output()?;
    support::assert_code(&output, 0);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(json["source"]["format"], format);
    Ok(())
}

#[test]
fn disks_made_by_qemu_img_are_written_as_qemu_img_reads_them() -> TestResult {
    if !support::tool_available("qemu-img") {
        return Ok(());
    }
    let dir = std::env::temp_dir().join(format!("bonk-qemu-img-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    let source = dir.join("disk.raw");
    fs::write(&source, disk())?;
    for (index, (format, arguments)) in DISKS.into_iter().enumerate() {
        let packed = dir.join(format!("disk-{index}.{format}"));
        let reference = dir.join(format!("reference-{index}.raw"));
        let target = dir.join(format!("target-{index}.img"));
        run(Command::new("qemu-img")
            .args(["convert", "-f", "raw"])
            .args(arguments)
            .args([&source, &packed]))?;
        // Named, not probed: a fixed VHD is a raw disk with a footer, which probing takes for the disk.
        run(Command::new("qemu-img")
            .args(["convert", "-f", arguments[1], "-O", "raw"])
            .args([&packed, &reference]))?;
        written_by_bonk(&packed, &target, format)?;
        let (expected, written) = (fs::read(&reference)?, fs::read(&target)?);
        assert!(expected.starts_with(&disk()), "{arguments:?}");
        assert!(
            written[..expected.len()] == expected,
            "{arguments:?}: not what qemu-img reads"
        );
    }
    fs::remove_dir_all(&dir)?;
    Ok(())
}
