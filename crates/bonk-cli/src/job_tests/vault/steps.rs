// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn shown(scenario: &Scenario, args: &[&str]) -> (u8, Vec<String>) {
    let args: Vec<&str> = args
        .iter()
        .copied()
        .filter(|arg| *arg != "--json")
        .chain(["--progress", "json"])
        .collect();
    let (code, out, _) = scenario.run(&args);
    let mut phases: Vec<String> = out
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|event| event["phase"].as_str().map(str::to_owned))
        .collect();
    phases.dedup();
    (code, phases)
}

#[test]
fn each_action_announces_its_step_before_the_drive_is_opened() {
    let (scenario, cache) = vault_scenario(Some(GRUB), "cache-steps");
    let cache = cache.arg();
    let init = init_args(&cache, &[]);
    assert_eq!(
        shown(&scenario, &init),
        (
            0,
            ["download", "authorize", "write"]
                .map(str::to_owned)
                .to_vec()
        )
    );
    let mut update = init.clone();
    update[1] = "update";
    assert_eq!(
        shown(&scenario, &update),
        (0, vec!["download".to_owned(), "authorize".to_owned()])
    );
    let iso = iso_file(
        "arch-steps.iso",
        &[
            ("arch/boot/x86_64/vmlinuz-linux", 1),
            ("arch/boot/x86_64/initramfs-linux.img", 1),
        ],
    );
    let iso = iso.display().to_string();
    let (code, phases) = shown(&scenario, &["vault", "add", "usb-a", &iso, "--yes"]);
    assert_eq!(
        (code, phases.join(" ").as_str()),
        (0, "authorize write verify")
    );
    let _ = std::fs::remove_file(iso);
}

#[test]
fn a_new_grub_announces_its_write() {
    let (mut scenario, cache) = vault_scenario(Some(GRUB), "cache-new-grub");
    let cache = cache.arg();
    let mut args = init_args(&cache, &[]);
    assert_eq!(shown(&scenario, &args).0, 0);
    scenario.catalog = served_catalog(Some(b"MZ test grub, next version"));
    args[1] = "update";
    let (code, phases) = shown(&scenario, &args);
    assert_eq!(
        (code, phases.join(" ").as_str()),
        (0, "download authorize write")
    );
}

#[test]
fn a_stop_before_grub_is_downloaded_opens_no_drive() {
    for action in ["init", "update"] {
        let (mut scenario, cache) = vault_scenario(Some(GRUB), "cache-stopped");
        scenario.cancel = true;
        let cache = cache.arg();
        let mut args = init_args(&cache, &[]);
        args[1] = action;
        let (code, phases) = shown(&scenario, &args);
        assert_eq!((code, phases.as_slice()), (EXIT_CANCELLED, [].as_slice()));
        assert!(scenario.log().is_empty(), "{:?}", scenario.log());
    }
}
