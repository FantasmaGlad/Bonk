// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::{Arc, Mutex};

use bonk_hal::notify::{Notice, Notifications, Notifier};

use super::vault::{GRUB, init_args, iso_file, vault_scenario};
use super::*;
use crate::notices::Opener;

#[derive(Clone, Default)]
pub(crate) struct Shown(Arc<Mutex<Vec<Notice>>>);

struct Recorder(Shown);

impl Notifier for Recorder {
    fn show(&mut self, notice: &Notice) {
        self.0.0.lock().expect("notices").push(notice.clone());
    }
}

impl Shown {
    pub(crate) fn opener(&self) -> Opener {
        let shown = self.clone();
        Opener::new(move || {
            let shown = shown.clone();
            Notifications::start_with(move || Box::new(Recorder(shown)))
        })
    }

    pub(crate) fn last(&self) -> Option<(String, String)> {
        let shown = self.0.lock().expect("notices");
        shown
            .last()
            .filter(|notice| notice.last)
            .map(|notice| (notice.title.clone(), notice.body.clone()))
    }
}

fn written(scenario: &Scenario, source: &TempSource) {
    let (code, _, err) = scenario.run(&["write", "usb-a", &source.arg(), "--yes"]);
    assert_eq!(code, 0, "{err}");
}

#[test]
fn a_long_command_notifies_only_when_asked() {
    let source = TempSource::new("notify-silent", 1 << 20);
    let scenario = Scenario::new();
    written(&scenario, &source);
    let (code, _, _) = scenario.run(&["verify", "usb-a", &source.arg()]);
    assert_eq!(code, 0);
    assert_eq!(scenario.notices.last(), None);
}

#[test]
fn write_verify_and_backup_name_their_end() {
    let source = TempSource::new("notify-end", 1 << 20);
    let scenario = Scenario::sized(2 << 20);
    let saved = TempSource::path("notify-saved");
    let (image, file) = (source.arg(), saved.arg());
    let cases: [(&[&str], &str, &str); 3] = [
        (
            &["write", "usb-a", &image, "--yes", "--notify"],
            "Drive ready",
            "Written and verified.",
        ),
        (
            &["verify", "usb-a", &image, "--notify"],
            "Verification passed",
            "The drive is identical to the image.",
        ),
        (
            &["backup", "usb-a", &file, "--notify"],
            "Backup done",
            &file,
        ),
    ];
    for (args, title, body) in cases {
        let (code, _, err) = scenario.run(args);
        assert_eq!(code, 0, "{args:?}: {err}");
        assert_eq!(
            scenario.notices.last(),
            Some((title.to_owned(), body.to_owned())),
            "{args:?}"
        );
    }
}

#[test]
fn a_failure_and_a_cancel_are_notified() {
    let source = TempSource::new("notify-failed", 1 << 20);
    let mut scenario = Scenario::new();
    let (code, _, _) = scenario.run(&["verify", "usb-a", &source.arg(), "--notify"]);
    assert_eq!(code, EXIT_VERIFY_FAILED);
    let (title, body) = scenario.notices.last().expect("a last notice");
    assert_eq!(title, "Failed");
    assert!(body.starts_with("E4002: "), "{body}");
    scenario.cancel = true;
    scenario.run(&["verify", "usb-a", &source.arg(), "--notify"]);
    let (title, _) = scenario.notices.last().expect("a last notice");
    assert_eq!(title, "Cancelled");
}

#[test]
fn the_vault_notifies_when_ready_and_when_an_image_is_added() {
    let (scenario, cache) = vault_scenario(Some(GRUB), "notify-vault");
    let cache = cache.arg();
    let (code, _, err) = scenario.run(&init_args(&cache, &["--dry-run", "--notify"]));
    assert_eq!(code, 0, "{err}");
    assert_eq!(scenario.notices.last(), None, "a plan writes nothing");
    let (code, _, err) = scenario.run(&init_args(&cache, &["--notify"]));
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        scenario.notices.last(),
        Some((
            "Vault ready".to_owned(),
            "It can receive ISO images.".to_owned()
        ))
    );
    let iso = iso_file(
        "notify-x86_64.iso",
        &[
            ("arch/boot/x86_64/vmlinuz-linux", 1),
            ("arch/boot/x86_64/initramfs-linux.img", 1),
        ],
    );
    let (iso_arg, name) = (
        iso.display().to_string(),
        iso.file_name().and_then(|n| n.to_str()).expect("name"),
    );
    let (code, _, err) = scenario.run(&["vault", "add", "usb-a", &iso_arg, "--yes", "--notify"]);
    let _ = std::fs::remove_file(&iso);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        scenario.notices.last(),
        Some(("Added to the vault".to_owned(), name.to_owned()))
    );
}

#[test]
fn a_catalog_download_that_fails_is_notified() {
    let scenario = Scenario::new();
    let cache = TempSource::path("notify-download");
    let (code, _, _) = scenario.run(&[
        "catalog",
        "download",
        "no-such-image",
        "--catalog-url",
        "https://catalogue.test/",
        "--cache-dir",
        &cache.arg(),
        "--notify",
    ]);
    assert_ne!(code, 0);
    let (title, _) = scenario.notices.last().expect("a last notice");
    assert_eq!(title, "Failed");
}
