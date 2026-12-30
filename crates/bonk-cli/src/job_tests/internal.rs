// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::vault::*;
use super::*;

#[test]
fn internal_disk_refused_with_yes_alone() {
    let source = TempSource::new("internal-yes", 4096);
    let scenario = with_internal();
    let (code, _, err) =
        scenario.run(&["write", "sata-x", &source.arg(), "--yes", "--show-internal"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains(CONFIRMATION_REQUIRED), "{err}");
    assert!(err.contains("--force"), "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
}

#[test]
fn internal_disk_written_with_force_without_yes_or_question() {
    let source = TempSource::new("internal-force", 4096);
    let scenario = with_internal();
    let (code, _, err) = scenario.run(&[
        "write",
        "sata-x",
        &source.arg(),
        "--show-internal",
        "--force",
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(scenario.log().iter().any(|l| l == "unmount:sata-x"));
}

#[test]
fn force_stands_for_yes_on_a_key() {
    let source = TempSource::new("force-key", 4096);
    let (code, _, err) = Scenario::new().run(&["write", "usb-a", &source.arg(), "--force"]);
    assert_eq!(code, 0, "{err}");
}

#[test]
fn force_opens_neither_a_hidden_internal_disk_nor_a_system_disk() {
    let source = TempSource::new("force-forbidden", 4096);
    let scenario = with_internal();
    let (code, _, err) = scenario.run(&["write", "sata-x", &source.arg(), "--force"]);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(err.contains("E2001"), "{err}");
    let mut scenario = Scenario::new();
    scenario.enumerations = vec![vec![usb("S1"), system_disk()]];
    let (code, _, err) = scenario.run(&[
        "write",
        "nvme-sys",
        &source.arg(),
        "--force",
        "--show-internal",
    ]);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(scenario.log().is_empty());
}

#[test]
fn setting_does_not_allow_writing_to_an_internal_disk() {
    let source = TempSource::new("internal-setting", 4096);
    let mut scenario = with_internal();
    scenario.vars = vec![("BONK_VIEW_SHOW_INTERNAL".to_owned(), "1".to_owned())];
    let (code, _, err) = scenario.run(&["write", "sata-x", &source.arg(), "--force"]);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(err.contains("E2001"), "{err}");
    assert!(scenario.log().is_empty());
    let (code, out, _) = scenario.run(&["list"]);
    assert_eq!(code, 0);
    assert!(out.contains("sata-x"), "{out}");
}

#[test]
fn repairing_an_internal_disk_also_requires_force() {
    let scenario = with_internal();
    let (code, _, err) = scenario.run(&["repair-gpt", "sata-x", "--yes", "--show-internal"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains(CONFIRMATION_REQUIRED), "{err}");
}

fn vault_on_an_internal_disk(cache: &str) -> (Scenario, TempSource) {
    let (mut scenario, cache) = vault_scenario(Some(GRUB), cache);
    let disk = Disk {
        size_bytes: VAULT_DISK,
        ..internal()
    };
    scenario.enumerations = vec![vec![usb("S1"), disk]];
    let args = [
        "vault",
        "init",
        "sata-x",
        "--show-internal",
        "--force",
        "--catalog-url",
        BASE,
        "--cache-dir",
        &cache.arg(),
    ];
    let (code, _, err) = scenario.run(&args);
    assert_eq!(code, 0, "{err}");
    scenario.log.borrow_mut().clear();
    (scenario, cache)
}

#[test]
fn changing_a_vault_on_an_internal_disk_requires_force() {
    let (mut scenario, cache) = vault_on_an_internal_disk("internal-vault");
    let cache = cache.arg();
    let iso = iso_file(
        "internal-arch.iso",
        &[
            ("arch/boot/x86_64/vmlinuz-linux", 1),
            ("arch/boot/x86_64/initramfs-linux.img", 1),
        ],
    );
    let (path, name) = (
        iso.display().to_string(),
        iso.file_name().unwrap().to_string_lossy().into_owned(),
    );
    scenario.catalog = served_catalog(Some(b"MZ test grub, next version"));
    let edits: [&[&str]; 3] = [
        &["vault", "add", "sata-x", &path],
        &["vault", "remove", "sata-x", &name],
        &[
            "vault",
            "update",
            "sata-x",
            "--catalog-url",
            BASE,
            "--cache-dir",
            &cache,
        ],
    ];
    for edit in edits {
        let before = scenario.written(VAULT_DISK as usize);
        let (code, _, err) = scenario.run(&[edit, &["--yes", "--show-internal"]].concat());
        assert_eq!(code, EXIT_USAGE, "{edit:?}: {err}");
        assert!(err.contains(CONFIRMATION_REQUIRED), "{edit:?}: {err}");
        assert!(err.contains("its vault would be changed"), "{err}");
        assert!(scenario.log().is_empty(), "{:?}", scenario.log());
        assert!(scenario.written(VAULT_DISK as usize) == before, "{edit:?}");
        let (code, _, err) = scenario.run(&[edit, &["--force", "--show-internal"]].concat());
        assert_eq!(code, 0, "{edit:?}: {err}");
        assert!(scenario.written(VAULT_DISK as usize) != before, "{edit:?}");
        scenario.log.borrow_mut().clear();
    }
    let _ = std::fs::remove_file(&iso);
}

#[test]
fn asking_whether_an_internal_vault_is_up_to_date_needs_no_force() {
    let (scenario, cache) = vault_on_an_internal_disk("internal-vault-plan");
    let (code, out, err) = scenario.run(&[
        "vault",
        "update",
        "sata-x",
        "--show-internal",
        "--catalog-url",
        BASE,
        "--cache-dir",
        &cache.arg(),
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("already up to date"), "{out}");
}
