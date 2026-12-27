// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;
use bonk_ui::library::{LibraryMessage, parse};
use bonk_ui::model::WriteState;

const SHA: &str = "0f7d0e1fa2b5d64e1c0a3e8a4f42ac1b5e0d37a1c2e7f62f6c8c4b0f0a1e9d33";

pub(super) fn with_one_image() -> App {
    let mut app = loaded(sample());
    let listing = format!(
        r#"{{"directory":"/cache","entries":[
            {{"name":"debian-13-amd64-netinst.iso","sha256":"{SHA}","bytes":786432000,"partial":false,"modified":1794441600}},
            {{"name":"ubuntu.iso.part","sha256":"{}","bytes":1048576,"partial":true,"modified":1794400000}}
        ]}}"#,
        "1".repeat(64)
    );
    let _ = app.update(Message::Library(LibraryMessage::Open));
    let _ = app.update(Message::Library(LibraryMessage::Listed(parse(
        listing.as_bytes(),
    ))));
    app
}

#[test]
fn library_shows_each_kept_image() {
    let app = with_one_image();
    let done = format!(
        "{} · 2026-11-12",
        bonk_hal::format_size(786_432_000, bonk_hal::Lang::Fr)
    );
    let cut = format!(
        "{} · 2026-11-11 · téléchargement incomplet",
        bonk_hal::format_size(1_048_576, bonk_hal::Lang::Fr)
    );
    for present in [
        "Bibliothèque",
        "debian-13-amd64-netinst.iso",
        &done,
        &cut,
        "Supprimer",
    ] {
        assert!(shows(&app, present), "{present}");
    }
    assert!(!shows(&app, "Test key"));
}

#[test]
fn writing_from_the_library_fills_the_panel_with_the_hash() {
    let mut app = with_one_image();
    let _ = app.update(Message::Library(LibraryMessage::Write(SHA.to_owned())));
    assert!(shows(
        &app,
        "debian-13-amd64-netinst.iso est choisie : sélectionnez le disque où l'écrire."
    ));
    let _ = app.update(Message::Select("usb-key".to_owned()));
    assert_eq!(app.library.chosen, None);
    let WriteState::Draft { image, hash, .. } = &app.write else {
        panic!("write panel expected");
    };
    assert!(image.ends_with("debian-13-amd64-netinst.iso"), "{image}");
    assert_eq!(hash, SHA);
    assert!(
        app.equivalents()
            .iter()
            .any(|command| command.contains(&format!("--sha256 {SHA}")))
    );
}
