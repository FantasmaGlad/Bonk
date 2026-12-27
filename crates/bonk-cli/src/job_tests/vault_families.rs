// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::vault::*;
use super::*;

#[test]
fn iso_the_menu_cannot_boot_is_refused_before_the_disk() {
    let (scenario, _cache) = vault_scenario(Some(GRUB), "cache-refusal");
    let unknown = iso_file("unknown.iso", &[("boot/vmlinuz", 1)]);
    let extension = iso_file(
        "debian-live.img",
        &[("live/vmlinuz", 1), ("live/initrd.img", 1)],
    );
    let not_iso = std::env::temp_dir().join(format!("bonk-job-{}-zero.iso", std::process::id()));
    std::fs::write(&not_iso, vec![0u8; 64 * 2048]).expect("test file");
    for path in [&unknown, &extension, &not_iso] {
        let arg = path.display().to_string();
        let (code, _, err) = scenario.run(&["vault", "add", "usb-a", &arg, "--yes"]);
        assert_eq!(code, EXIT_USAGE, "{err}");
        assert!(err.contains("E7004"), "{err}");
    }
    assert!(scenario.log().is_empty(), "{:?}", scenario.log());
    for path in [&unknown, &extension, &not_iso] {
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn vault_menu_follows_the_catalog_families() {
    let mut families = bonk_core::vault::default_families();
    families.retain(|family| family.id != "arch");
    let served = format!(
        r#","vault_families":{}"#,
        serde_json::to_string(&families).expect("JSON")
    );
    let mut scenario = Scenario::sized(VAULT_DISK);
    scenario.catalog = served_catalog_with(&[("x86_64", GRUB)], None, &served);
    let cache = TempSource::path("cache-families");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    let disk = scenario.written(VAULT_DISK as usize);
    let menu = bonk_core::vault::menu(&families);
    assert!(
        disk.windows(menu.len()).any(|w| w == menu.as_bytes()),
        "menu of the served families"
    );
    let arch = iso_file(
        "arch-without-family.iso",
        &[
            ("arch/boot/x86_64/vmlinuz-linux", 1),
            ("arch/boot/x86_64/initramfs-linux.img", 1),
        ],
    );
    let arg = arch.display().to_string();
    let (code, _, err) = scenario.run(&["vault", "add", "usb-a", &arg, "--yes"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(
        err.contains("does not start Arch Linux yet") && err.contains("E7004"),
        "{err}"
    );
    let _ = std::fs::remove_file(&arch);
}

#[test]
fn add_recognizes_a_family_only_the_saved_catalog_knows() {
    let mut families = bonk_core::vault::default_families();
    families.push(bonk_core::vault::VaultFamily {
        id: "mint".to_owned(),
        name: "Linux Mint".to_owned(),
        detect: vec![vec![
            "casper/vmlinuz".to_owned(),
            "casper/initrd.lz".to_owned(),
        ]],
        label_prefix: None,
        kernel: "casper/vmlinuz".to_owned(),
        initrd: "casper/initrd.lz".to_owned(),
        options: "boot=casper iso-scan/filename={path}".to_owned(),
        location: false,
        initrd_extra: None,
    });
    let served = format!(
        r#","vault_families":{}"#,
        serde_json::to_string(&families).expect("JSON")
    );
    let mut scenario = Scenario::sized(VAULT_DISK);
    scenario.catalog = served_catalog_with(&[("x86_64", GRUB)], None, &served);
    let cache = TempSource::path("cache-served-family");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    let mint = iso_file(
        "linuxmint.iso",
        &[("casper/vmlinuz", 1), ("casper/initrd.lz", 1)],
    );
    let arg = mint.display().to_string();
    let (code, out, err) = scenario.run(&[
        "vault",
        "add",
        "usb-a",
        &arg,
        "--yes",
        "--json",
        "--cache-dir",
        &cache,
    ]);
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["family"], "mint");
    let _ = std::fs::remove_file(&mint);
}

fn with_mint() -> Vec<bonk_core::vault::VaultFamily> {
    let mut families = bonk_core::vault::default_families();
    families.retain(|family| family.id != "mint");
    families.push(bonk_core::vault::VaultFamily {
        id: "mint".to_owned(),
        name: "Linux Mint".to_owned(),
        detect: vec![vec![
            "casper/vmlinuz".to_owned(),
            "casper/initrd.lz".to_owned(),
        ]],
        label_prefix: None,
        kernel: "casper/vmlinuz".to_owned(),
        initrd: "casper/initrd.lz".to_owned(),
        options: "boot=casper iso-scan/filename={path}".to_owned(),
        location: false,
        initrd_extra: None,
    });
    families
}

#[test]
fn candidate_families_from_a_file_prepare_the_vault_and_admit_the_iso() {
    let mut scenario = Scenario::sized(VAULT_DISK);
    scenario.catalog = served_catalog_with(&[("x86_64", GRUB)], None, "");
    let cache = TempSource::path("cache-candidate-families");
    let cache = cache.arg();
    let file = TempSource::from_bytes(
        "candidate-families.json",
        serde_json::to_string(&with_mint())
            .expect("JSON")
            .as_bytes(),
    );
    let file = file.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &["--families", &file]));
    assert_eq!(code, 0, "{err}");
    let menu = bonk_core::vault::menu(&with_mint());
    let disk = scenario.written(VAULT_DISK as usize);
    assert!(
        disk.windows(menu.len()).any(|w| w == menu.as_bytes()),
        "menu of the families from the file"
    );
    let mint = iso_file(
        "mint-candidate.iso",
        &[("casper/vmlinuz", 1), ("casper/initrd.lz", 1)],
    );
    let arg = mint.display().to_string();
    let (code, out, err) = scenario.run(&[
        "vault",
        "add",
        "usb-a",
        &arg,
        "--yes",
        "--json",
        "--families",
        &file,
    ]);
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["family"], "mint");
    let _ = std::fs::remove_file(&mint);
}

#[test]
fn refused_or_unreadable_families_file_writes_nothing() {
    let mut hostile = with_mint();
    hostile[0].options = "quiet; reboot".to_owned();
    let cases = [
        (
            "hostile-families.json",
            serde_json::to_string(&hostile).expect("JSON"),
        ),
        ("empty-families.json", "[]".to_owned()),
        ("unreadable-families.json", "{".to_owned()),
    ];
    for (name, text) in cases {
        let mut scenario = Scenario::sized(VAULT_DISK);
        scenario.catalog = served_catalog_with(&[("x86_64", GRUB)], None, "");
        let cache = TempSource::path(&format!("cache-{name}"));
        let cache = cache.arg();
        let file = TempSource::from_bytes(name, text.as_bytes());
        let file = file.arg();
        let (code, _, err) = scenario.run(&init_args(&cache, &["--families", &file]));
        assert_eq!(code, EXIT_USAGE, "{name}: {err}");
        assert!(err.contains("[E0001]"), "{name}: {err}");
        assert!(scenario.log().is_empty(), "{name}: no disk touched");
    }
}

#[test]
fn vault_help_and_errors_fix_no_family() {
    use clap::CommandFactory;
    let mut cli = crate::grammar::Cli::command();
    let help = cli
        .find_subcommand_mut("vault")
        .and_then(|vault| vault.find_subcommand_mut("add"))
        .map(|add| add.render_long_help().to_string())
        .expect("vault add help");
    let (_, explained, _) = Scenario::new().run(&["explain", "E7004"]);
    for text in [help, explained] {
        assert!(text.contains("bonk info"), "{text}");
        for family in bonk_core::vault::default_families() {
            assert!(!text.contains(&family.name), "{}: {text}", family.name);
        }
    }
}
