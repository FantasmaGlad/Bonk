use super::*;

fn run_with_config(
    args: &[&str],
    file: &std::path::Path,
    vars: &[(&str, &str)],
    disks: Vec<Disk>,
) -> RunResult {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let views = RefCell::new(None);
    let env = Env {
        bonk_log: None,
        config_path: Some(file.to_path_buf()),
        vars: vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        io: job::Io::default(),
        optical: job::Optical::default(),
        catalog: crate::catalog::Access::default(),
        notices: crate::notices::Opener::default(),
        privileged: bonk_hal::platform::current().is_privileged(),
        windowless: false,
        installs_route: false,
    };
    let code = execute(
        std::iter::once("bonk").chain(args.iter().copied()),
        &env,
        &mut out,
        &mut err,
        |_| Ok(()),
        || Ok(disks.clone()),
        |view| {
            *views.borrow_mut() = Some(view);
            Ok(())
        },
    );
    RunResult {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
        log_installed: false,
        window_opened: views.borrow().is_some(),
    }
}

fn config_file(label: &str) -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!("bonk-cli-config-{}-{label}", std::process::id()))
        .join("config.json")
}

fn window_view(file: &std::path::Path) -> ViewDefaults {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let view = RefCell::new(ViewDefaults::default());
    let env = Env {
        config_path: Some(file.to_path_buf()),
        ..Env::default()
    };
    let code = execute(
        ["bonk"],
        &env,
        &mut out,
        &mut err,
        |_| Ok(()),
        || Ok(vec![]),
        |v| {
            *view.borrow_mut() = v.view;
            Ok(())
        },
    );
    assert_eq!(code, 0);
    view.into_inner()
}

#[test]
fn config_set_then_list_then_effect_on_list_and_window() -> Result<(), Box<dyn std::error::Error>> {
    let file = config_file("effect");
    let _ = std::fs::remove_dir_all(file.parent().ok_or("parent")?);
    let r = run_with_config(
        &["config", "set", "view.show_all", "true"],
        &file,
        &[],
        vec![],
    );
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.err);
    let r = run_with_config(&["config", "list"], &file, &[], vec![]);
    assert!(
        r.out.contains("view.show_all") && r.out.contains("(file)"),
        "{}",
        r.out
    );
    let r = run_with_config(&["list"], &file, &[], sample());
    assert!(r.out.contains("nvme-system"), "{}", r.out);
    let r = run_with_config(
        &["list"],
        &file,
        &[("BONK_VIEW_SHOW_ALL", "false")],
        sample(),
    );
    assert!(!r.out.contains("nvme-system"), "{}", r.out);
    let view = window_view(&file);
    assert!(view.show_all && !view.show_internal);
    let _ = std::fs::remove_dir_all(file.parent().ok_or("parent")?);
    Ok(())
}

#[test]
fn config_refuses_an_invalid_value_with_the_usage_code() {
    let file = config_file("refusal");
    let r = run_with_config(&["config", "set", "lang", "de"], &file, &[], vec![]);
    assert_eq!(r.code, EXIT_USAGE);
    assert!(
        r.err.contains("values: auto, en, fr") && r.err.trim_end().ends_with("[E5002]"),
        "{}",
        r.err
    );
    assert!(!file.exists());
    let r = run_with_config(&["config", "get", "unknown"], &file, &[], vec![]);
    assert_eq!(r.code, EXIT_USAGE);
}

#[test]
fn unreadable_config_file_does_not_block_list() -> Result<(), Box<dyn std::error::Error>> {
    let file = config_file("broken");
    std::fs::create_dir_all(file.parent().ok_or("parent")?)?;
    std::fs::write(&file, "{ broken")?;
    let r = run_with_config(&["list"], &file, &[], sample());
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.contains("usb-key"));
    let r = run_with_config(&["config", "list"], &file, &[], vec![]);
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.err.contains("unreadable"), "{}", r.err);
    let _ = std::fs::remove_dir_all(file.parent().ok_or("parent")?);
    Ok(())
}

#[test]
fn unsavable_config_is_a_write_error() -> Result<(), Box<dyn std::error::Error>> {
    let file = config_file("write");
    let folder = file.parent().ok_or("parent")?;
    std::fs::create_dir_all(folder)?;
    // A folder where the temporary file goes: the write fails whatever the user's rights.
    std::fs::create_dir_all(file.with_extension("json.tmp"))?;
    let r = run_with_config(&["config", "set", "lang", "fr"], &file, &[], vec![]);
    assert_eq!(r.code, crate::errors::EXIT_RUNTIME_ERROR, "{}", r.err);
    assert!(r.err.trim_end().ends_with("[E5004]"), "{}", r.err);
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

#[test]
fn proxy_password_stays_in_a_private_file() -> Result<(), Box<dyn std::error::Error>> {
    let file = config_file("proxy");
    let proxy = "socks5h://me:secret@127.0.0.1:9050";
    let r = run_with_config(&["config", "set", "proxy", proxy], &file, &[], vec![]);
    assert_eq!(
        (r.code, r.out.trim()),
        (0, "proxy = socks5h://me:***@127.0.0.1:9050"),
        "{}",
        r.err
    );
    for args in [
        &["config", "list"][..],
        &["config", "list", "--json"],
        &["config", "get", "proxy"],
    ] {
        let r = run_with_config(args, &file, &[], vec![]);
        assert!(
            r.out.contains("me:***@") && !r.out.contains("secret"),
            "{args:?} : {}",
            r.out
        );
    }
    let credentials = file.with_file_name("proxy-credentials");
    assert!(!std::fs::read_to_string(&file)?.contains("secret"));
    assert_eq!(std::fs::read_to_string(&credentials)?.trim_end(), proxy);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for private in [&file, &credentials] {
            assert_eq!(
                std::fs::metadata(private)?.permissions().mode() & 0o777,
                0o600
            );
        }
    }
    let refused = run_with_config(
        &["config", "set", "proxy", "socks5://me:secret@h:1"],
        &file,
        &[],
        vec![],
    );
    assert!(
        refused.code != 0 && !refused.err.contains("secret"),
        "{}",
        refused.err
    );
    if let Some(dir) = file.parent() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

#[test]
fn the_window_refuses_proxy_but_opens_on_a_refused_setting() {
    if bonk_hal::platform::current().is_privileged() {
        return;
    }
    let file = config_file("window-proxy");
    for args in [
        &["--proxy", "http://h:3128"][..],
        &["gui", "--proxy", "http://h:3128"],
    ] {
        let r = run_with_config(args, &file, &[], vec![]);
        assert!(r.code != 0 && !r.window_opened, "{args:?}");
        assert!(r.err.contains("bonk config set proxy"), "{}", r.err);
    }
    let r = run_with_config(
        &[],
        &file,
        &[("BONK_PROXY", "socks4://u:secret@h:1")],
        vec![],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.window_opened && !r.err.contains("secret"));
    let r = run_with_config(
        &["catalog", "list"],
        &file,
        &[("BONK_PROXY", "socks4://h:1")],
        vec![],
    );
    assert!(r.code != 0 && r.err.contains("proxy setting"), "{}", r.err);
}
