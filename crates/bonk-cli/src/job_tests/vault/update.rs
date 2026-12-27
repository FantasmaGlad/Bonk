// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn update_json(scenario: &Scenario, cache: &str, extra: &[&str]) -> serde_json::Value {
    let mut args = vec![
        "vault",
        "update",
        "usb-a",
        "--json",
        "--catalog-url",
        BASE,
        "--cache-dir",
        cache,
    ];
    args.extend_from_slice(extra);
    let (code, out, err) = scenario.run(&args);
    assert_eq!(code, 0, "{err}");
    serde_json::from_str(&out).expect("JSON")
}

#[test]
fn updating_grub_keeps_the_isos() {
    let (mut scenario, cache) = vault_scenario(Some(GRUB), "cache-maj");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    let arch = iso_file(
        "arch-maj.iso",
        &[
            ("arch/boot/x86_64/vmlinuz-linux", 1),
            ("arch/boot/x86_64/initramfs-linux.img", 1),
        ],
    );
    let arch_arg = arch.display().to_string();
    let (code, _, err) = scenario.run(&["vault", "add", "usb-a", &arch_arg, "--yes"]);
    assert_eq!(code, 0, "{err}");
    let run = |scenario: &Scenario, extra: &[&str]| update_json(scenario, &cache, extra);
    assert_eq!(run(&scenario, &[])["up_to_date"], true);

    scenario.catalog = served_catalog(Some(b"MZ test grub, next version"));
    let check = run(&scenario, &[]);
    assert_eq!(
        (check["up_to_date"].clone(), check["updated"].clone()),
        (false.into(), false.into())
    );
    let done = run(&scenario, &["--yes"]);
    assert_eq!(
        (done["updated"].clone(), done["verified"].clone()),
        (true.into(), true.into())
    );
    assert_eq!(run(&scenario, &["--yes"])["up_to_date"], true);

    let (code, out, _) = scenario.run(&["vault", "list", "usb-a", "--json"]);
    assert_eq!(code, 0);
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    let name = arch.file_name().and_then(|n| n.to_str()).expect("name");
    assert_eq!(value["images"][0]["path"], name);
    let _ = std::fs::remove_file(&arch);
}

fn bios_images() -> (Vec<u8>, Vec<u8>) {
    let mut boot = vec![0xEB; 512];
    boot[510..].copy_from_slice(&[0x55, 0xAA]);
    let mut core = vec![0xC0; 1024];
    core[400..512].fill(0);
    (boot, core)
}

#[test]
fn vault_also_boots_bios_when_the_catalog_offers_bios_grub() {
    let (boot, core) = bios_images();
    let (mut scenario, cache) = vault_scenario(Some(GRUB), "cache-bios");
    scenario.catalog = served_catalog_with(&[("x86_64", GRUB)], Some((&boot, &core)), "");
    let cache = cache.arg();
    let (code, out, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["bios"], true);
    assert_eq!(
        value["grub"]["bios"],
        serde_json::json!({"boot": sha256(&boot), "core": sha256(&core)})
    );
    let mbr = scenario.written(512);
    assert_eq!((mbr[..3].to_vec(), mbr[0x1BE]), (vec![0xEB; 3], 0x80));
    assert_eq!(update_json(&scenario, &cache, &[])["up_to_date"], true);

    let mut older = core.clone();
    older[700] ^= 1;
    scenario.catalog = served_catalog_with(&[("x86_64", GRUB)], Some((&boot, &older)), "");
    let planned = update_json(&scenario, &cache, &[]);
    assert_eq!(
        (
            planned["event"].clone(),
            planned["dry_run"].clone(),
            planned["updated"].clone()
        ),
        ("plan".into(), true.into(), false.into())
    );
    let done = update_json(&scenario, &cache, &["--yes"]);
    assert_eq!(
        (done["updated"].clone(), done["bios"].clone()),
        (true.into(), true.into())
    );

    let folder = TempSource::path("grub-local-without-bios");
    std::fs::create_dir_all(&folder.0).expect("folder");
    std::fs::write(folder.0.join("BOOTX64.EFI"), GRUB).expect("file");
    let dir = folder.arg();
    let (code, out, err) = scenario.run(&init_args(&cache, &["--grub-dir", &dir]));
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(
        (value["bios"].clone(), value["grub"]["bios"].clone()),
        (false.into(), serde_json::json!({}))
    );
}
