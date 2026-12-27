// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn missing_udev_database_fails() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    fs::remove_dir_all(fake.base().join("run/udev/data"))?;
    assert!(matches!(
        enumerate(&fake.roots()),
        Err(EnumerateError::Malformed { .. })
    ));
    Ok(())
}

#[test]
fn unreadable_mounts_fail() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    fs::remove_file(fake.base().join("proc/self/mountinfo"))?;
    assert!(matches!(
        enumerate(&fake.roots()),
        Err(EnumerateError::Io { .. })
    ));
    fake.mountinfo("line without separator\n")?;
    assert!(matches!(
        enumerate(&fake.roots()),
        Err(EnumerateError::Malformed { .. })
    ));
    Ok(())
}

#[test]
fn unreadable_size_fails() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    fake.put(&format!("sys/{NVME_PATH}/size"), "plenty\n")?;
    assert!(matches!(
        enumerate(&fake.roots()),
        Err(EnumerateError::Malformed { .. })
    ));
    Ok(())
}

#[test]
fn source_reads_are_recorded_with_their_content() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    let (disks, reads) = enumerate_recorded(&fake.roots());
    assert_eq!(disks?.len(), 1);
    let mountinfo = reads
        .iter()
        .find(|r| r.path.ends_with("proc/self/mountinfo"))
        .ok_or("mountinfo not recorded")?;
    assert!(mountinfo.ok && mountinfo.kind == "file");
    assert!(
        mountinfo
            .content
            .as_deref()
            .is_some_and(|c| c.contains("/boot/efi"))
    );
    assert!(
        reads.iter().any(|r| !r.ok && r.error.is_some()),
        "{reads:?}"
    );
    assert!(
        reads
            .iter()
            .any(|r| r.kind == "dir" && r.path.ends_with("sys/block"))
    );
    let again = enumerate(&fake.roots())?;
    assert_eq!(again.len(), 1);
    let (_, none_left) = enumerate_recorded(&fake.roots());
    assert_eq!(
        none_left
            .iter()
            .filter(|r| r.path.ends_with("proc/swaps"))
            .count(),
        1
    );
    Ok(())
}

#[test]
fn replayed_capture_gives_back_the_same_disks() -> Result<(), Box<dyn Error>> {
    let fake = FakeRoot::new("enum")?;
    desktop(&fake)?;
    usb_stick(&fake)?;
    fake.disk("loop3", "devices/virtual/block/loop3", "7:3", 2048, &[])?;
    fake.partition(NVME_PATH, "nvme0n1p3", 3, "259:3", 2048)?;
    fs::write(
        fake.base()
            .join("sys")
            .join(USB_PATH)
            .join("sdb1/holders/dm-0"),
        "",
    )?;
    let (original, reads) = enumerate_recorded(&fake.roots());
    let original = original?;
    assert!(
        reads
            .iter()
            .any(|r| r.kind == "link" && r.path.ends_with("sys/block/sdb")),
        "links not recorded"
    );
    let replayed = enumerate_from_reads(&reads)?;
    assert_eq!(replayed, original);
    assert_eq!(find(&replayed, "/dev/sdb")?.bus, Bus::Usb);
    assert_eq!(find(&replayed, "/dev/sdb")?.partitions[0].holders, ["dm-0"]);
    let without_links: Vec<_> = reads.iter().filter(|r| r.kind != "link").cloned().collect();
    assert!(
        enumerate_from_reads(&without_links).map_or(true, |d| d.is_empty()
            || d.iter().all(|x| x.bus != Bus::Usb))
    );
    assert!(
        !std::env::temp_dir()
            .read_dir()?
            .filter_map(Result::ok)
            .any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with(&format!("bonk-fixture-{}-", std::process::id())))
    );
    Ok(())
}

#[test]
fn octal_escapes() {
    assert_eq!(unescape_octal("/a\\040b"), "/a b");
    assert_eq!(unescape_octal("/a\\134b"), "/a\\b");
    assert_eq!(unescape_octal("/a\\04"), "/a\\04");
    assert_eq!(unescape_octal("/a\\"), "/a\\");
    assert_eq!(unescape_octal("/a\\999"), "/a\\999");
    assert_eq!(unescape_octal("/no/escape"), "/no/escape");
}

#[test]
fn natural_order_of_names() {
    let mut names = vec!["loop10", "loop2", "sda", "nvme0n1", "loop1", "sdb", "sdaa"];
    names.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(
        names,
        ["loop1", "loop2", "loop10", "nvme0n1", "sda", "sdaa", "sdb"]
    );
}

#[test]
fn capture_cannot_write_outside_its_tree() -> Result<(), Box<dyn Error>> {
    let read = |path: &str, kind: &str, content: &str| crate::enumerate::SourceRead {
        path: path.to_owned(),
        kind: kind.to_owned(),
        ok: true,
        bytes: None,
        error: None,
        micros: 0,
        content: Some(content.to_owned()),
    };
    let fake = FakeRoot::new("enum")?;
    let base = fake.base().join("tree");
    let outside = fake.base().join("outside");
    for reads in [
        vec![read("/sys/../../outside", "file", "x")],
        vec![read("/../outside", "file", "x")],
        vec![read("/sys/block/sdz/holders", "dir", "../../../outside")],
        vec![read("/sys/block/sdz", "link", "../../outside")],
    ] {
        let refused = replay::build_tree(&base, &reads).err().map(|e| e.kind());
        assert_eq!(refused, Some(std::io::ErrorKind::InvalidData), "{reads:?}");
        assert!(!outside.exists(), "{reads:?}");
    }
    replay::build_tree(&base, &[read("/sys/block/sdz/size", "file", "8")])?;
    assert_eq!(fs::read_to_string(base.join("sys/block/sdz/size"))?, "8");
    Ok(())
}
