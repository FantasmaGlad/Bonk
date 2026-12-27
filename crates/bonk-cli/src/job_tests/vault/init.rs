// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn preparing_a_vault_writes_catalog_grub_then_reads_back() {
    let (scenario, cache) = vault_scenario(Some(GRUB), "cache-prepare");
    let cache = cache.arg();
    let (code, out, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        scenario.log(),
        [
            "prepare:/dev/sdb",
            "unmount:usb-a",
            "open:/dev/sdb:ReadWrite",
            "drop_cache",
            "rescan:/dev/sdb"
        ]
    );
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["layout"]["table"], "mbr");
    assert_eq!(value["vault_label"], "BonkVault");
    assert_eq!(value["grub"]["version"], "2.14");
    assert_eq!(
        value["grub"]["efi"],
        serde_json::json!({"x86_64": sha256(GRUB)})
    );
    assert_eq!(value["verified"], true);

    let (code, out, err) = scenario.run(&["vault", "list", "usb-a", "--json"]);
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["images"], serde_json::json!([]));
    let listing = &scenario.log()[5..];
    assert!(
        listing.contains(&"open:/dev/sdb:ReadOnly".to_owned())
            && !listing.iter().any(|l| l.starts_with("unmount")),
        "{listing:?}"
    );
}

#[test]
fn cached_grub_serves_offline() {
    let (mut scenario, cache) = vault_scenario(Some(GRUB), "cache-offline");
    let cache = cache.arg();
    assert_eq!(scenario.run(&init_args(&cache, &[])).0, 0);
    scenario.catalog.files = Rc::new(HashMap::new());
    let (code, out, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("\"2.14\""), "{out}");
}

#[test]
fn without_catalog_grub_nothing_is_written() {
    let (scenario, cache) = vault_scenario(None, "cache-without-grub");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, EXIT_SOURCE, "{err}");
    assert!(err.contains("E3009") && err.contains("GRUB"), "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
}

#[test]
fn local_grub_checked_against_the_catalog() {
    let (scenario, cache) = vault_scenario(Some(GRUB), "cache-local");
    let cache = cache.arg();
    let folder = TempSource::path("grub-local");
    std::fs::create_dir_all(&folder.0).expect("folder");
    std::fs::write(folder.0.join("BOOTX64.EFI"), b"other grub").expect("file");
    let dir = folder.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &["--grub-dir", &dir]));
    assert_eq!(code, EXIT_SOURCE, "{err}");
    assert!(err.contains("hash differs"), "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
    std::fs::write(folder.0.join("BOOTX64.EFI"), GRUB).expect("file");
    let (code, _, err) = scenario.run(&init_args(&cache, &["--grub-dir", &dir]));
    assert_eq!(code, 0, "{err}");
}

#[test]
fn grub_for_each_processor_written_and_checked() {
    const ARM: &[u8] = b"MZ grub arm64 de test";
    let mut scenario = Scenario::sized(VAULT_DISK);
    scenario.catalog =
        served_catalog_for(&[("x86_64", GRUB), ("aarch64", ARM), ("mips64", b"MZ other")]);
    let cache = TempSource::path("cache-processors");
    let cache = cache.arg();
    let (code, out, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(
        value["grub"]["efi"],
        serde_json::json!({"aarch64": sha256(ARM), "x86_64": sha256(GRUB)})
    );
    assert_eq!(value["verified"], true);

    let folder = TempSource::path("grub-processors");
    std::fs::create_dir_all(&folder.0).expect("folder");
    std::fs::write(folder.0.join("BOOTX64.EFI"), GRUB).expect("file");
    let dir = folder.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &["--grub-dir", &dir]));
    assert_eq!(code, EXIT_SOURCE, "{err}");
    assert!(err.contains("BOOTAA64.EFI"), "{err}");
    std::fs::write(folder.0.join("BOOTAA64.EFI"), ARM).expect("file");
    let (code, _, err) = scenario.run(&init_args(&cache, &["--grub-dir", &dir]));
    assert_eq!(code, 0, "{err}");
}

#[test]
fn without_confirmation_or_as_a_plan_nothing_is_written() {
    let scenario = Scenario::sized(VAULT_DISK);
    let (code, _, err) = scenario.run(&["vault", "init", "usb-a"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains("E2004"), "{err}");
    let (code, out, err) = scenario.run(&["vault", "init", "usb-a", "--dry-run", "--table", "gpt"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Plan") && out.contains("Table: gpt"), "{out}");
    assert!(
        out.contains("Secure Boot off") && out.contains("BitLocker"),
        "{out}"
    );
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
    assert!(scenario.written(1024).iter().all(|b| *b == 0));
}

#[test]
fn disk_too_small_or_system_is_refused_before_any_action() {
    let mut scenario = Scenario::new();
    scenario.catalog = served_catalog(Some(GRUB));
    let cache = TempSource::path("cache-small");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("E7001"), "{err}");
    let (code, _, err) = scenario.run(&[
        "vault",
        "init",
        "nvme-sys",
        "--force",
        "--show-internal",
        "--dry-run",
    ]);
    assert_eq!(code, EXIT_TARGET_REFUSED, "{err}");
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
}
