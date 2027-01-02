// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Control;
use bonk_ops::errors::Code;
use bonk_ops::job::Deps;

use super::*;

#[test]
fn listing_a_disk_that_is_not_a_vault_gives_e7003() {
    let scenario = Scenario::sized(VAULT_DISK);
    let (code, _, err) = scenario.run(&["vault", "list", "usb-a"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("E7003"), "{err}");
    let (code, _, err) = scenario.run(&["format", "usb-a", "--fs", "exfat", "--yes"]);
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = scenario.run(&["vault", "list", "usb-a"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("E7003"), "{err}");
}

#[test]
fn add_then_remove_an_iso_on_the_vault() {
    let (scenario, cache) = vault_scenario(Some(GRUB), "cache-add");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    let arch = iso_file(
        "archlinux-x86_64.iso",
        &[
            ("arch/boot/x86_64/vmlinuz-linux", 1),
            ("arch/boot/x86_64/initramfs-linux.img", 1),
        ],
    );
    let arch_arg = arch.display().to_string();
    let name = arch
        .file_name()
        .and_then(|n| n.to_str())
        .expect("name")
        .to_owned();

    let (code, _, err) = scenario.run(&["vault", "add", "usb-a", &arch_arg]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains("E2004"), "{err}");
    assert!(scenario.awake.borrow().is_empty());

    let (code, out, err) = scenario.run(&["vault", "add", "usb-a", &arch_arg, "--yes", "--json"]);
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["family"], "arch");
    assert_eq!(value["name"], name.as_str());
    assert_eq!(value["verified"], true);
    assert_eq!(*scenario.awake.borrow(), ["Adding a file to a vault"]);
    let (code, out, err) = scenario.run(&["vault", "list", "usb-a", "--json"]);
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["images"][0]["path"], name.as_str());

    let (code, _, err) = scenario.run(&["vault", "add", "usb-a", &arch_arg, "--yes"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains("E7006"), "{err}");

    let (code, out, err) = scenario.run(&["vault", "remove", "usb-a", &name, "--yes"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Removed from the vault"), "{out}");
    let (code, out, _) = scenario.run(&["vault", "list", "usb-a", "--json"]);
    assert_eq!(code, 0);
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(value["images"], serde_json::json!([]));
    let (code, _, err) = scenario.run(&["vault", "remove", "usb-a", &name, "--yes"]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains("E7006"), "{err}");
    let _ = std::fs::remove_file(&arch);
}

#[test]
fn anaconda_installer_enters_the_vault_with_its_slot() {
    let (scenario, cache) = vault_scenario(Some(GRUB), "cache-anaconda");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    let alma = iso_file(
        "AlmaLinux-10.3-aarch64-boot.iso",
        &[
            ("images/pxeboot/vmlinuz", 1),
            ("images/pxeboot/initrd.img", 1),
            ("images/install.img", 1),
            ("EFI/BOOT/BOOTAA64.EFI", 1),
        ],
    );
    let alma_arg = alma.display().to_string();
    let (code, out, err) = scenario.run(&["vault", "add", "usb-a", &alma_arg, "--yes", "--json"]);
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(
        (value["family"].as_str(), value["arch"].as_str()),
        (Some("anaconda"), Some("aarch64"))
    );
    let _ = std::fs::remove_file(&alma);
}

#[test]
fn catalog_image_does_not_download_without_confirmation() {
    let (scenario, _cache) = vault_scenario(Some(GRUB), "cache-without-yes");
    let (code, _, err) = scenario.run(&[
        "vault",
        "add",
        "usb-a",
        "--image",
        "almalinux-10-boot-aarch64",
    ]);
    assert_eq!(code, EXIT_USAGE, "{err}");
    assert!(err.contains("E2004"), "{err}");
    let (code, _, err) = scenario.run(&[
        "vault",
        "add",
        "usb-a",
        "/x.iso",
        "--image",
        "almalinux-10-boot-aarch64",
    ]);
    assert_eq!(code, EXIT_USAGE, "{err}");
}

#[test]
fn iso_with_spaces_in_its_name_enters_with_underscores() {
    let (scenario, cache) = vault_scenario(Some(GRUB), "cache-space");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    let debian = iso_file(
        "debian live.iso",
        &[("live/vmlinuz", 1), ("live/initrd.img", 1)],
    );
    let arg = debian.display().to_string();
    let (code, out, err) = scenario.run(&["vault", "add", "usb-a", &arg, "--yes", "--json"]);
    assert_eq!(code, 0, "{err}");
    let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    let kept = value["name"].as_str().unwrap_or_default();
    assert!(
        kept.ends_with("debian_live.iso") && !kept.contains(' '),
        "{kept}"
    );
    let _ = std::fs::remove_file(&debian);
}

fn arch_catalog(image: &[u8]) -> ServedCatalog {
    let sha256 = sha256(image);
    signed_catalog(
        &format!(
            r#""families":[{{"id":"arch","name":"Arch Linux","icon":"icons/arch.svg","icon_sha256":"{sha256}"}}],"images":[{{"id":"arch-x86_64","family":"arch","name":"Arch Linux","version":"2026.11","channel":"stable","released":"2026-11-01","arch":"x86_64","homepage":"https://archlinux.org/","url":"https://e.org/arch.iso","sha256":"{sha256}","size_bytes":{}}}]"#,
            image.len()
        ),
        HashMap::new(),
    )
}

#[test]
fn a_cancelled_catalog_download_says_so_and_keeps_the_file() {
    let image = vec![7; 4096];
    let (mut scenario, cache) = vault_scenario(None, "cache-cancelled");
    let cache = cache.arg();
    scenario.catalog = arch_catalog(&image);
    let kept = std::path::Path::new(&cache)
        .join("images")
        .join(sha256(&image));
    std::fs::create_dir_all(&kept).expect("cache");
    std::fs::write(kept.join("arch.iso"), &image).expect("kept image");
    let fetched = |scenario: &Scenario| {
        let (enumerate, io) = (scenario.enumerate(), scenario.io());
        let deps = Deps {
            enumerate: &enumerate,
            io: &io,
        };
        let request = crate::catalog::download::Request {
            id: "arch-x86_64",
            catalog_url: Some(BASE),
            cache_dir: Some(std::path::Path::new(&cache)),
            destination: crate::catalog::Destination::Cache,
        };
        let access = scenario.catalog.access();
        crate::catalog::download::fetch_checked(&request, &access, &deps, &mut |_| {
            Control::Continue
        })
        .map_err(|error| error.code)
    };
    assert!(fetched(&scenario).is_ok());
    scenario.cancel = true;
    assert_eq!(fetched(&scenario).err(), Some(Code::Cancelled));
    assert!(kept.join("arch.iso").exists());
}

#[test]
fn a_catalog_image_changed_before_its_copy_is_refused() {
    let (mut scenario, cache) = vault_scenario(Some(GRUB), "cache-changed");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &[]));
    assert_eq!(code, 0, "{err}");
    let arch = |size| {
        bonk_core::iso9660::testing::image(
            "ARCH_202611",
            &[
                ("arch/boot/x86_64/vmlinuz-linux", size),
                ("arch/boot/x86_64/initramfs-linux.img", 1),
            ],
        )
    };
    let (listed, other) = (arch(1), arch(2));
    let sha256 = sha256(&listed);
    scenario.catalog = arch_catalog(&listed);
    let kept = std::path::Path::new(&cache).join("images").join(&sha256);
    std::fs::create_dir_all(&kept).expect("cache");
    let kept = kept.join("arch.iso");
    let args = [
        "vault",
        "add",
        "usb-a",
        "--image",
        "arch-x86_64",
        "--catalog-url",
        BASE,
        "--cache-dir",
        &cache,
        "--yes",
    ];
    std::fs::write(&kept, &listed).expect("kept image");
    let path = kept.clone();
    scenario.on_unmount = Some(Rc::new(move || {
        std::fs::write(&path, &other).expect("kept image");
    }));
    let (code, out, err) = scenario.run(&args);
    assert_ne!(code, 0, "{out}");
    assert!(err.contains("SHA-256"), "{err}");
    std::fs::write(&kept, &listed).expect("kept image");
    scenario.on_unmount = None;
    let (code, _, err) = scenario.run(&args);
    assert_eq!(code, 0, "{err}");
}
