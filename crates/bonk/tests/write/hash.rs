use super::*;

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
