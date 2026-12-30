// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use clap::CommandFactory;

use super::*;

#[test]
fn another_thread_can_log_while_the_window_is_open() {
    if bonk_hal::platform::current().is_privileged() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let code = run_in(
            ["bonk", "-v", "gui"],
            Some(|_| {
                std::thread::spawn(|| {
                    log::warn!(target: "bonk::gui", "log from another thread");
                })
                .join()
                .map_err(|_| "the thread panicked".to_owned())
            }),
            Env::default(),
        );
        let _ = tx.send(code == ExitCode::SUCCESS);
    });
    assert_eq!(
        rx.recv_timeout(std::time::Duration::from_secs(10)),
        Ok(true),
        "deadlock: the log of another thread waits for the stderr lock"
    );
}

#[test]
fn without_a_command_the_window_opens() {
    let r = run_with(&[], None, vec![], Ok(()));
    assert_eq!(r.code, 0);
    assert!(r.window_opened && r.log_installed);
    assert!(r.out.is_empty());
}

#[test]
fn verbose_without_a_command_opens_the_window_with_the_log() {
    for args in [&["-v"][..], &["-vv"], &["gui", "-v"]] {
        let r = run_with(args, None, vec![], Ok(()));
        assert_eq!(r.code, 0, "{args:?}");
        assert!(r.window_opened && r.log_installed, "{args:?}");
    }
}

#[test]
fn window_failure_points_to_the_command_line() {
    let r = run_with(&[], None, vec![], Err("no display".to_owned()));
    assert_eq!(r.code, EXIT_RUNTIME_ERROR);
    assert!(
        r.err
            .starts_with("bonk: error: could not open the graphical interface: no display"),
        "{}",
        r.err
    );
    assert!(r.err.contains("bonk --help"), "{}", r.err);
}

#[test]
fn log_options_are_accepted_after_the_command() {
    let r = run_with(
        &[
            "list",
            "-vv",
            "--log-format",
            "json",
            "--log-file",
            "/tmp/x.log",
        ],
        None,
        sample(),
        Ok(()),
    );
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.log_installed);
}

#[test]
fn invalid_log_setting_is_a_usage_error() {
    let r = run_with(&["list"], Some("gui=chatty"), sample(), Ok(()));
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.err.contains("unknown log level"), "{}", r.err);
    assert!(!r.log_installed && r.out.is_empty());
}

#[test]
fn log_that_cannot_be_installed_is_a_runtime_error() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = execute(
        ["bonk", "list"],
        &Env::default(),
        &mut out,
        &mut err,
        |_| Err("log: cannot open".to_owned()),
        || Ok(vec![]),
        |_| Ok(()),
    );
    assert_eq!(code, EXIT_RUNTIME_ERROR);
    assert!(out.is_empty());
}

fn requested_window(args: &[&str]) -> (u8, Option<Option<String>>, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let received = RefCell::new(None);
    let code = execute(
        std::iter::once("bonk").chain(args.iter().copied()),
        &Env::default(),
        &mut out,
        &mut err,
        |_| Ok(()),
        || Ok(vec![]),
        |request| {
            *received.borrow_mut() = Some(request.image);
            Ok(())
        },
    );
    (
        code,
        received.into_inner(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn window_opens_on_the_named_image_or_on_a_link_image() {
    let image = Some(Some("ubuntu-26.04-desktop-x86_64".to_owned()));
    assert_eq!(
        requested_window(&["gui", "--image", "ubuntu-26.04-desktop-x86_64"]).1,
        image
    );
    assert_eq!(
        requested_window(&[
            "gui",
            "--link",
            "bonk://install/ubuntu-26.04-desktop-x86_64"
        ])
        .1,
        image
    );
    assert_eq!(requested_window(&["gui"]).1, Some(None));
    assert_eq!(requested_window(&[]).1, Some(None));
}

#[test]
fn link_that_is_not_a_catalog_image_opens_nothing() {
    for args in [
        &["gui", "--link", "https://example.org/x.iso"][..],
        &["gui", "--link", "bonk://install/ubuntu?disk=sda"],
        &["gui", "--link", "bonk://write/ubuntu"],
        &["gui", "--image", "https://example.org/x.iso"],
        &["gui", "--image", "../x"],
    ] {
        let (code, received, err) = requested_window(args);
        assert_eq!(code, EXIT_USAGE, "{args:?} {err}");
        assert_eq!(received, None, "{args:?}");
        assert!(err.contains("[E"), "{err}");
    }
    let (code, received, _) = requested_window(&["gui", "--link", "--yes"]);
    assert_eq!((code, received), (EXIT_USAGE, None));
    let (code, received, _) =
        requested_window(&["gui", "--image", "a", "--link", "bonk://install/a"]);
    assert_eq!((code, received), (EXIT_USAGE, None));
}

#[test]
fn without_window_or_command_help_shows() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let env = Env {
        windowless: true,
        ..Env::default()
    };
    let code = execute(
        ["bonk"],
        &env,
        &mut out,
        &mut err,
        |_| Ok(()),
        || Ok(vec![]),
        |_| Err("this version is command line only, without a window".to_owned()),
    );
    let out = String::from_utf8_lossy(&out);
    assert_eq!(code, 0);
    assert!(out.contains("Usage: bonk"), "{out}");
    assert!(err.is_empty());
    let code = execute(
        ["bonk", "gui"],
        &env,
        &mut Vec::new(),
        &mut err,
        |_| Ok(()),
        || Ok(vec![]),
        |_| Err("this version is command line only, without a window".to_owned()),
    );
    assert_eq!(code, EXIT_RUNTIME_ERROR);
    assert!(String::from_utf8_lossy(&err).contains("[E5003]"));
}

#[test]
fn only_the_argument_of_a_relaunch_carries_the_incognito_of_the_session() {
    for (args, handed_over) in [
        (&["gui"][..], None),
        (&["--session-incognito=true"], Some(true)),
        (&["-v", "gui", "--session-incognito=false"], Some(false)),
    ] {
        let received = RefCell::new(None);
        let env = Env {
            vars: vec![("BONK_SESSION_INCOGNITO".to_owned(), "false".to_owned())],
            ..Env::default()
        };
        let code = execute(
            std::iter::once("bonk").chain(args.iter().copied()),
            &env,
            &mut Vec::new(),
            &mut Vec::new(),
            |_| Ok(()),
            || Ok(vec![]),
            |request| {
                *received.borrow_mut() = Some(request.session_incognito);
                Ok(())
            },
        );
        assert_eq!((code, received.into_inner()), (0, Some(handed_over)));
    }
    let help = crate::grammar::Cli::command()
        .render_long_help()
        .to_string();
    assert!(!help.contains("session-incognito") && !help.contains("proxy-is-tor"));
}

#[test]
fn every_command_the_window_sends_through_tor_accepts_the_proof() {
    for command in [
        "bonk catalog list --json",
        "bonk catalog download debian-13 --progress json",
        "bonk write usb-a --image debian-13 --yes --progress json",
        "bonk burn sr0 --image debian-13 --yes --progress json",
        "bonk vault init usb-a --yes --progress json",
    ] {
        let proof = ["--proxy-is-tor", "--proxy", "socks5h://127.0.0.1:9050"];
        let parsed = crate::startup::parse(command.split(' ').chain(proof));
        let asked = parsed.map(|cli| cli.global.proxy().is_tor);
        assert!(matches!(asked, Ok(true)), "{command}: {asked:?}");
    }
}

#[test]
fn the_incognito_of_the_session_has_one_written_form() {
    let (code, received, _) = requested_window(&["--session-incognito", "false"]);
    assert_eq!((code, received), (EXIT_USAGE, None));
}
