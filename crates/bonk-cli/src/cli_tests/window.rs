use super::*;

/// A stderr lock held while the window is open would block forever every other thread that logs (enumeration,
/// timer) under `bonk -v`.
#[test]
fn another_thread_can_log_while_the_window_is_open() {
    // Elevated (Windows runner), the window refuses to open before reaching what is tested here.
    if bonk_hal::platform::current().is_privileged() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let code = run(
            ["bonk", "-v", "gui"],
            Some(|_| {
                std::thread::spawn(|| {
                    log::warn!(target: "bonk::gui", "journal depuis un autre fil");
                })
                .join()
                .map_err(|_| "le fil a paniqué".to_owned())
            }),
        );
        let _ = tx.send(code == ExitCode::SUCCESS);
    });
    assert_eq!(
        rx.recv_timeout(std::time::Duration::from_secs(10)),
        Ok(true),
        "blocage : le journal d'un autre fil attend le verrou de stderr"
    );
}

#[test]
fn without_a_command_the_window_opens() {
    let r = lancer_avec(&[], None, vec![], Ok(()));
    assert_eq!(r.code, 0);
    assert!(r.fenetre_ouverte && r.journal_installe);
    assert!(r.out.is_empty());
}

#[test]
fn verbose_without_a_command_opens_the_window_with_the_log() {
    for args in [&["-v"][..], &["-vv"], &["gui", "-v"]] {
        let r = lancer_avec(args, None, vec![], Ok(()));
        assert_eq!(r.code, 0, "{args:?}");
        assert!(r.fenetre_ouverte && r.journal_installe, "{args:?}");
    }
}

#[test]
fn window_failure_points_to_the_command_line() {
    let r = lancer_avec(&[], None, vec![], Err("aucun affichage".to_owned()));
    assert_eq!(r.code, EXIT_RUNTIME_ERROR);
    assert!(
        r.err
            .starts_with("bonk: error: could not open the graphical interface: aucun affichage"),
        "{}",
        r.err
    );
    assert!(r.err.contains("bonk --help"), "{}", r.err);
}

#[test]
fn log_options_are_accepted_after_the_command() {
    let r = lancer_avec(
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
    assert!(r.journal_installe);
}

#[test]
fn invalid_log_setting_is_a_usage_error() {
    let r = lancer_avec(&["list"], Some("gui=bavard"), sample(), Ok(()));
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.err.contains("unknown log level"), "{}", r.err);
    assert!(!r.journal_installe && r.out.is_empty());
}

#[test]
fn log_that_cannot_be_installed_is_a_runtime_error() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = execute(
        ["bonk", "list"],
        &Env::default(),
        &mut out,
        &mut err,
        |_| Err("journal : ouverture impossible".to_owned()),
        || Ok(vec![]),
        |_| Ok(()),
    );
    assert_eq!(code, EXIT_RUNTIME_ERROR);
    assert!(out.is_empty());
}

/// Exit code, the image handed to the window (`None` if it did not open), and the error text.
fn fenetre_demandee(args: &[&str]) -> (u8, Option<Option<String>>, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let recue = RefCell::new(None);
    let code = execute(
        std::iter::once("bonk").chain(args.iter().copied()),
        &Env::default(),
        &mut out,
        &mut err,
        |_| Ok(()),
        || Ok(vec![]),
        |request| {
            *recue.borrow_mut() = Some(request.image);
            Ok(())
        },
    );
    (
        code,
        recue.into_inner(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn window_opens_on_the_named_image_or_on_a_link_image() {
    let image = Some(Some("ubuntu-26.04-desktop-x86_64".to_owned()));
    assert_eq!(
        fenetre_demandee(&["gui", "--image", "ubuntu-26.04-desktop-x86_64"]).1,
        image
    );
    assert_eq!(
        fenetre_demandee(&[
            "gui",
            "--link",
            "bonk://install/ubuntu-26.04-desktop-x86_64"
        ])
        .1,
        image
    );
    assert_eq!(fenetre_demandee(&["gui"]).1, Some(None));
    assert_eq!(fenetre_demandee(&[]).1, Some(None));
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
        let (code, recue, err) = fenetre_demandee(args);
        assert_eq!(code, EXIT_USAGE, "{args:?} {err}");
        assert_eq!(recue, None, "{args:?}");
        assert!(err.contains("[E"), "{err}");
    }
    let (code, recue, _) = fenetre_demandee(&["gui", "--link", "--yes"]);
    assert_eq!((code, recue), (EXIT_USAGE, None));
    let (code, recue, _) = fenetre_demandee(&["gui", "--image", "a", "--link", "bonk://install/a"]);
    assert_eq!((code, recue), (EXIT_USAGE, None));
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
