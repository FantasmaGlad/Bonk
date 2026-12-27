// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

fn shows_at(app: &App, width: f32, text: &str) -> bool {
    Simulator::with_size(
        iced::Settings::default(),
        Size::new(width, 640.0),
        app.view(),
    )
    .find(text)
    .is_ok()
}

#[test]
fn wide_the_panel_is_beside_and_waits_for_a_disk() {
    let app = loaded(sample());
    assert!(shows_at(
        &app,
        960.0,
        "Choisissez un disque pour y écrire une image."
    ));
    assert!(!shows_at(
        &app,
        700.0,
        "Choisissez un disque pour y écrire une image."
    ));
}

#[test]
fn narrow_or_wide_the_chosen_disk_panel_shows() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Select("usb-key".to_owned()));
    for width in [700.0, 960.0] {
        assert!(shows_at(&app, width, "Test key"), "{width}");
        assert!(
            shows_at(&app, width, "ÉCRIRE UNE IMAGE SUR CE DISQUE"),
            "{width}"
        );
    }
}
