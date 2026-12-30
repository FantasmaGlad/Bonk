// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use super::*;
use crate::session::tests::received_by;

fn incognito_app() -> App {
    let mut app = App::default();
    let _ = app.update(Message::TorDetected(Some(
        "socks5h://127.0.0.1:9050".to_owned(),
    )));
    let _ = app.update(Message::ToggleTor(true));
    app
}

#[test]
fn the_relaunched_window_receives_the_incognito_of_the_session() {
    let mut app = incognito_app();
    for incognito in [true, false] {
        let _ = app.update(Message::ToggleTor(incognito));
        let command = settings::relaunch_command(Path::new("bonk"), &app.session);
        assert_eq!(received_by(&command, !incognito), incognito);
    }
}

#[test]
fn during_a_download_the_button_waits_and_the_window_says_why() {
    let mut app = incognito_app();
    app.browse.download = Some(bonk_ui::browse::DownloadState::Running {
        id: "debian-13".to_owned(),
        pid: None,
        step: None,
    });
    let _ = app.update(Message::ToggleTor(false));
    assert!(app.incognito());
    assert!(shows(
        &app,
        "Route : Tor. L'incognito pourra changer à la fin du transfert en cours."
    ));
}

#[test]
fn a_window_started_in_an_incognito_session_waits_for_tor() {
    let start = Start {
        session: incognito_app().session,
        image: Some("debian-13".to_owned()),
        ..Start::default()
    };
    let (app, effects) = App::started(start, Lang::En, PathBuf::new());
    assert!(app.tor_awaited() && !app.incognito_at_start);
    assert!(effects.contains(&Effect::DetectTor));
    let direct = Effect::LoadCatalog { proxy: None };
    assert!(!effects.contains(&direct), "{effects:?}");
}
