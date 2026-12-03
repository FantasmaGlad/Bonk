use super::*;

fn contient_a(app: &App, largeur: f32, texte: &str) -> bool {
    Simulator::with_size(
        iced::Settings::default(),
        Size::new(largeur, 640.0),
        app.view(),
    )
    .find(texte)
    .is_ok()
}

#[test]
fn wide_the_panel_is_beside_and_waits_for_a_disk() {
    let app = loaded(sample());
    assert!(contient_a(
        &app,
        960.0,
        "Choisissez un disque pour y écrire une image."
    ));
    assert!(!contient_a(
        &app,
        700.0,
        "Choisissez un disque pour y écrire une image."
    ));
}

#[test]
fn narrow_or_wide_the_chosen_disk_panel_shows() {
    let mut app = loaded(sample());
    let _ = app.update(Message::Select("usb-cle".to_owned()));
    for largeur in [700.0, 960.0] {
        assert!(contient_a(&app, largeur, "Cle de test"), "{largeur}");
        assert!(
            contient_a(&app, largeur, "ÉCRIRE UNE IMAGE SUR CE DISQUE"),
            "{largeur}"
        );
    }
}
