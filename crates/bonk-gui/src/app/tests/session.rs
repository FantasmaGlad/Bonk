// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use super::*;
use crate::session::tests::hands_over;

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
        assert!(hands_over(&command, incognito));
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

#[cfg(unix)]
mod with_a_witness {
    use std::os::unix::fs::symlink;
    use std::time::Instant;

    use super::*;

    struct Witness(PathBuf);

    impl Witness {
        fn new(name: &str) -> std::io::Result<Self> {
            let link = format!("bonk-witness-{name}-{}", std::process::id());
            let link = std::env::temp_dir().join(link);
            let _ = std::fs::remove_file(&link);
            let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/witness.sh");
            symlink(program, &link)?;
            Ok(Self(link))
        }

        fn log(&self) -> PathBuf {
            PathBuf::from(format!("{}.log", self.0.display()))
        }

        fn started_with(&self, arguments: &str) -> bool {
            let deadline = Instant::now() + Duration::from_secs(30);
            while Instant::now() < deadline {
                let log = std::fs::read_to_string(self.log()).unwrap_or_default();
                if log.lines().any(|line| line == arguments) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            false
        }
    }

    impl Drop for Witness {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.log());
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn ends(app: &App, stopped: Leaving) -> bool {
        let deadline = Instant::now() + Duration::from_secs(30);
        let leaving = || app.session.exits.leaving();
        while leaving() >= stopped && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        leaving() < stopped
    }

    fn app(witness: &Witness) -> App {
        let mut app = App {
            program: witness.0.clone(),
            ..App::default()
        };
        let tor = "socks5h://127.0.0.1:9050".to_owned();
        let _ = app.update(Message::TorDetected(Some(tor)));
        app
    }

    const READ: &str = "catalog list --json";
    const READ_THROUGH_TOR: &str =
        "catalog list --json --proxy-is-tor --proxy socks5h://127.0.0.1:9050";

    #[test]
    fn incognito_stops_the_direct_read_then_reads_through_tor() -> std::io::Result<()> {
        let witness = Witness::new("read")?;
        let mut app = app(&witness);
        let _ = app.update(Message::RequestImage("debian-13".to_owned()));
        assert!(witness.started_with(READ));
        let _ = app.update(Message::ToggleTor(true));
        assert!(app.closing_outside_tor() && !app.incognito());
        assert!(
            ends(&app, Leaving::OutsideTor),
            "the read outlives the switch"
        );
        let _ = app.update(Message::CatalogStopped);
        assert!(app.incognito());
        assert!(witness.started_with(READ_THROUGH_TOR));
        app.session.stop_reads();
        Ok(())
    }

    #[test]
    fn offline_stops_the_read_through_tor_too() -> std::io::Result<()> {
        let witness = Witness::new("offline")?;
        let mut app = app(&witness);
        let _ = app.update(Message::ToggleTor(true));
        let _ = app.update(Message::RequestImage("debian-13".to_owned()));
        assert!(witness.started_with(READ_THROUGH_TOR));
        let offline = bonk_ui::settings::SettingsMessage::Offline(true);
        let _ = app.update(Message::Settings(offline));
        assert!(app.going_offline());
        assert!(ends(&app, Leaving::ThroughTor));
        let _ = app.update(Message::CatalogStopped);
        assert!(app.offline && !app.going_offline());
        Ok(())
    }

    #[test]
    fn incognito_stops_a_proxy_test() -> std::io::Result<()> {
        let witness = Witness::new("test")?;
        let mut app = app(&witness);
        app.proxy.saved = bonk_net::ProxyAddress::parse("http://192.0.2.1:3128")
            .map_or(bonk_net::ProxySetting::None, bonk_net::ProxySetting::Saved);
        let _ = app.update(Message::Proxy(ProxyMessage::Test));
        assert!(witness.started_with("network check --json"));
        let _ = app.update(Message::ToggleTor(true));
        assert!(!app.incognito() && ends(&app, Leaving::OutsideTor));
        let _ = app.update(Message::Proxy(ProxyMessage::Stopped));
        assert!(app.incognito());
        Ok(())
    }

    fn stopped_while<T: Send>(
        witness: &Witness,
        arguments: &str,
        run: impl Fn(&crate::exits::Exit) -> T + Sync,
    ) -> std::io::Result<T> {
        let exits = crate::exits::Exits::default();
        let exit = exits.open(Leaving::OutsideTor);
        let ended = std::thread::scope(|scope| {
            let running = scope.spawn(|| run(&exit));
            assert!(witness.started_with(arguments));
            exits.stop(Leaving::OutsideTor);
            running.join()
        });
        ended.map_err(|_| std::io::Error::other("the reader panicked"))
    }

    #[test]
    fn what_bonk_stops_is_no_failure() -> std::io::Result<()> {
        let witness = Witness::new("stopped")?;
        let read = stopped_while(&witness, READ, |exit| {
            catalog::read(&witness.0, None, exit).map(|shelf| shelf.is_none())
        })?;
        assert_eq!(read, Ok(true));
        let tested = stopped_while(&witness, "network check --json", |exit| {
            proxy::test(&witness.0, None, exit)
        })?;
        assert_eq!(tested, Ok(None));
        Ok(())
    }

    #[test]
    fn a_relaunch_leaves_no_direct_read_behind() -> std::io::Result<()> {
        let witness = Witness::new("relaunch")?;
        let mut app = app(&witness);
        let _ = app.update(Message::RequestImage("debian-13".to_owned()));
        assert!(witness.started_with(READ));
        let _ = settings::relaunch_command(&witness.0, &app.session);
        assert!(ends(&app, Leaving::OutsideTor));
        Ok(())
    }
}
