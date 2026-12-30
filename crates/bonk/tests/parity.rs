// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_gui::{ViewOptions, WriteView, equivalent_commands};

const IMAGES: [&str; 4] = [
    "/tmp/debian.iso",
    "/home/u/Mes images/ubuntu 24.04.img.xz",
    "/tmp/d'artagnan; rm -rf ~.img",
    "~/downloads/$HOME.img",
];

#[test]
fn every_equivalent_command_is_accepted_by_the_cli() -> Result<(), String> {
    let ids = [
        None,
        Some("usb-SanDisk_Cruzer_Blade_4C530001-0:0"),
        Some("nvme-eui.002538bc31bf297e"),
        Some("dev-loop0"),
        Some("usb key with space"),
        Some("it's; rm -rf /"),
    ];
    let mut verified = 0;
    for (bits, image) in (0..8u8).flat_map(|b| IMAGES.iter().map(move |i| (b, *i))) {
        let options = ViewOptions {
            show_internal: bits & 1 != 0,
            allow_virtual: bits & 2 != 0,
            show_all: bits & 4 != 0,
            offline: false,
            incognito: false,
            notify: false,
        };
        for selection in ids {
            let commands = equivalent_commands(options, selection, Some(WriteView::image(image)));
            assert_eq!(commands.len(), 1 + 2 * usize::from(selection.is_some()));
            for command in &commands {
                let words = bonk_cli::check_command_line(command)
                    .map_err(|e| format!("{command:?} refused: {e}"))?;
                verified += 1;
                assert_eq!(
                    words.iter().any(|m| m == "--all"),
                    options.show_all && words[1] == "list"
                );
                assert_eq!(
                    words.iter().any(|m| m == "--show-internal"),
                    options.show_internal
                );
                assert_eq!(
                    words.iter().any(|m| m == "--allow-virtual"),
                    options.allow_virtual
                );
                if words[1] == "info" || words[1] == "write" {
                    assert_eq!(Some(words[2].as_str()), selection, "{command:?}");
                }
                if words[1] == "write" {
                    assert_eq!(words[3], image, "{command:?}");
                    assert!(words.iter().any(|m| m == "--yes"));
                }
            }
        }
    }
    assert_eq!(verified, 8 * IMAGES.len() * (6 + 5 * 2));
    Ok(())
}

fn accepted_with(view: WriteView<'_>, expected_args: &[&str]) -> Result<(), String> {
    let commands = equivalent_commands(ViewOptions::default(), Some("ata-a"), Some(view));
    let words = bonk_cli::check_command_line(&commands[2])
        .map_err(|e| format!("{:?} refused: {e}", commands[2]))?;
    for expected in expected_args {
        assert!(
            words.iter().any(|m| m == expected),
            "{expected} missing from {:?}",
            commands[2]
        );
    }
    Ok(())
}

#[test]
fn window_write_options_are_accepted_by_the_cli() -> Result<(), String> {
    let hex = "a".repeat(64);
    let cases: [(WriteView<'_>, &[&str]); 7] = [
        (WriteView::image("x.iso"), &[]),
        (
            WriteView {
                hash: &hex,
                ..WriteView::image("x.iso")
            },
            &["--sha256", &hex],
        ),
        (
            WriteView {
                hash: "https://a.org/SHA256SUMS",
                ..WriteView::image("x.iso")
            },
            &["--sha256-file", "https://a.org/SHA256SUMS"],
        ),
        (
            WriteView {
                raw: true,
                mbr: false,
                ..WriteView::image("x.img")
            },
            &["--mode", "raw", "--table", "gpt"],
        ),
        (
            WriteView {
                force: true,
                ..WriteView::image("x.iso")
            },
            &["--force"],
        ),
        (
            WriteView {
                hash: &hex,
                file_name: Some("GLF-OS-STABLE.iso"),
                hybrid: false,
                ..WriteView::image("https://share.example/files/686/download")
            },
            &["--sha256", &hex, "--file-name", "GLF-OS-STABLE.iso"],
        ),
        (
            WriteView {
                hybrid: true,
                ..WriteView::image("nixos.iso")
            },
            &["--mode", "hybrid"],
        ),
    ];
    for (view, expected_args) in cases {
        accepted_with(view, expected_args)?;
    }
    Ok(())
}

#[test]
fn window_catalog_writes_are_accepted_by_the_cli() -> Result<(), String> {
    let hex = "a".repeat(64);
    accepted_with(
        WriteView {
            hash: &hex,
            file_name: Some("GLF-OS-STABLE.iso"),
            hybrid: true,
            catalog_id: Some("glf-os-stable"),
            ..WriteView::image("https://share.example/files/686/download")
        },
        &["--image", "glf-os-stable", "--mode", "hybrid"],
    )?;
    accepted_with(
        WriteView {
            raw: true,
            mbr: false,
            force: true,
            catalog_id: Some("ubuntu-26.04-desktop-x86_64"),
            ..WriteView::image("https://u/26.iso")
        },
        &[
            "--image",
            "ubuntu-26.04-desktop-x86_64",
            "--mode",
            "raw",
            "--table",
            "gpt",
            "--force",
        ],
    )?;
    accepted_with(
        WriteView {
            catalog_id: Some("raspberry-pi-os-arm64"),
            anyway: true,
            ..WriteView::image("https://r/pi.img.xz")
        },
        &["--image", "raspberry-pi-os-arm64", "--anyway"],
    )
}

#[test]
fn window_vault_download_and_cache_are_accepted_by_the_cli() -> Result<(), String> {
    use bonk_ui::vault::{VaultAction, vault_args};
    let mut launched = Vec::new();
    for disk in [
        "usb-SanDisk_Cruzer_Blade_4C530001-0:0",
        "usb key with space",
    ] {
        for (show_internal, allow_virtual) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            launched.push(vault_args(
                VaultAction::List,
                disk,
                None,
                show_internal,
                show_internal,
                allow_virtual,
            ));
            launched.push(vault_args(
                VaultAction::Prepare,
                disk,
                None,
                show_internal,
                show_internal,
                allow_virtual,
            ));
            launched.push(vault_args(
                VaultAction::Add,
                disk,
                Some(IMAGES[1]),
                show_internal,
                show_internal,
                allow_virtual,
            ));
            launched.push(vault_args(
                VaultAction::Update,
                disk,
                None,
                show_internal,
                show_internal,
                allow_virtual,
            ));
        }
    }
    launched.push(bonk_ui::browse::download_args("ubuntu-26.04-x86_64", None));
    launched.push(bonk_ui::browse::download_args(
        "ubuntu-26.04-x86_64",
        Some("socks5h://127.0.0.1:9050"),
    ));
    launched.push(bonk_ui::command::cache_list_args());
    launched.push(bonk_ui::command::cache_clean_args(&"a".repeat(64)));
    for args in &launched {
        bonk_cli::check_args(args).map_err(|e| format!("{args:?} refused: {e}"))?;
    }
    Ok(())
}

fn permitted_burn_options() -> Vec<bonk_ui::burn::BurnState> {
    use bonk_ui::burn::BurnState;
    let mut permitted = Vec::new();
    for bits in 0..4u8 {
        for speed in ["", "1", "48"] {
            for copies in ["", "2", "99"] {
                for verify in [true, false] {
                    let state = BurnState {
                        erase: bits & 1 != 0,
                        test: bits & 2 != 0,
                        speed: speed.to_owned(),
                        copies: copies.to_owned(),
                        verify,
                        ..BurnState::default()
                    };
                    if state.refusal(None).is_none() {
                        permitted.push(state);
                    }
                }
            }
        }
    }
    permitted
}

fn window_burn_views(hex: &str) -> Vec<bonk_ui::burn::BurnView<'_>> {
    use bonk_ui::burn::BurnView;
    let file = |image, hash, erase| BurnView {
        image,
        hash,
        catalog_id: None,
        erase,
        test: false,
        speed: None,
        copies: 1,
        verify: true,
        anyway: false,
    };
    let mut views = vec![
        file(IMAGES[1], "", false),
        file(IMAGES[2], hex, true),
        BurnView {
            catalog_id: Some("debian-13-netinst-x86_64"),
            ..file("https://d/debian.iso", hex, true)
        },
        BurnView {
            catalog_id: Some("raspberry-pi-os-arm64"),
            anyway: true,
            ..file("https://r/pi.img.xz", hex, false)
        },
    ];
    for (i, state) in permitted_burn_options().iter().enumerate() {
        let Ok(choice) = state.choice() else {
            continue;
        };
        views.push(with_choice(views[i % 3], choice));
    }
    views
}

fn with_choice(
    view: bonk_ui::burn::BurnView<'_>,
    choice: bonk_ui::burn::Choice,
) -> bonk_ui::burn::BurnView<'_> {
    bonk_ui::burn::BurnView {
        erase: choice.options.erase,
        test: choice.options.test,
        speed: choice.options.speed,
        copies: choice.copies,
        verify: choice.verify,
        ..view
    }
}

#[test]
fn window_burns_are_accepted_by_the_cli() -> Result<(), String> {
    use bonk_ui::burn::{burn_args, equivalent_command};
    let hex = "a".repeat(64);
    let views = window_burn_views(&hex);
    assert_eq!(views.len(), 4 + 2 * 3 * 3 * 2 + 3 * 2);
    for drive in ["usb-HL-DT-ST_DVDRAM_GP57", "drive with space"] {
        for view in &views {
            for proxy in [None, Some("socks5h://127.0.0.1:9050")] {
                let args = burn_args(drive, *view, proxy);
                bonk_cli::check_args(&args).map_err(|e| format!("{args:?} refused: {e}"))?;
            }
            let command = equivalent_command(drive, *view);
            let words = bonk_cli::check_command_line(&command)
                .map_err(|e| format!("{command:?} refused: {e}"))?;
            assert_eq!(words[1..3], ["burn", drive], "{command:?}");
            let has = |flag: &str| words.iter().any(|word| word == flag);
            assert_eq!(has("--erase"), view.erase);
            assert_eq!(has("--anyway"), view.anyway);
            assert_eq!(has("--test"), view.test);
            assert_eq!(has("--speed"), view.speed.is_some());
            assert_eq!(has("--copies"), view.copies != 1);
            assert_eq!(has("--no-verify"), !view.verify);
            assert!(has("--yes"));
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn the_app_burns_what_the_command_burns() -> Result<(), Box<dyn std::error::Error>> {
    use bonk_android::burner::{Options, Request, burn_job};
    use bonk_ui::burn::burn_args;
    const DRIVE: &str = "usb-S7-001-004";
    let hex = "a".repeat(64);
    let views = window_burn_views(&hex);
    let files: Vec<_> = views[..4]
        .iter()
        .filter(|view| view.catalog_id.is_none())
        .collect();
    assert_eq!(files.len(), 2);
    for state in permitted_burn_options() {
        let choice = state.choice().map_err(|refused| format!("{refused:?}"))?;
        let sent = serde_json::to_string(&Options::from(choice))?;
        for view in &files {
            let mut command =
                bonk_cli::burn_job(&burn_args(DRIVE, with_choice(**view, choice), None))?;
            command.elevation = bonk_hal::Elevation::Never;
            let request = Request {
                drive_id: DRIVE,
                device: "/dev/bus/usb/001/004",
                serial: "S7",
                source: view.image,
                sha256: (!view.hash.is_empty()).then(|| view.hash.to_owned()),
                options: serde_json::from_str(&sent)?,
            };
            assert_eq!(burn_job(&request), command);
        }
    }
    Ok(())
}

fn languages_from_the_menu() -> Vec<(&'static str, &'static str)> {
    use bonk_ui::model::{Effect, Message, Model, Nav};
    use bonk_ui::settings::{LangChoice, SettingsMessage};
    let mut found = Vec::new();
    for current in LangChoice::ALL {
        for steps in 0..LangChoice::ALL.len() {
            let (mut model, _) = Model::new(ViewOptions::default(), bonk_hal::Lang::En);
            model.lang_choice = current;
            let _ = model.update(Message::Settings(SettingsMessage::Open));
            let _ = model.update(Message::Settings(SettingsMessage::ToggleLanguages));
            let up = LangChoice::ALL.map(|_| Nav::Up);
            for key in up.into_iter().chain(vec![Nav::Down; steps]) {
                let _ = model.update(Message::Nav(key));
            }
            for effect in model.update(Message::Nav(Nav::Activate)) {
                if let Effect::Relaunch { key, value } = effect {
                    found.push((key, value));
                }
            }
        }
    }
    found
}

fn window_settings() -> Vec<(&'static str, &'static str)> {
    use bonk_ui::model::{Effect, Message, Model};
    use bonk_ui::settings::{SettingsMessage, ThemeChoice};
    let mut messages = vec![
        Message::ToggleInternal(true),
        Message::ToggleVirtual(true),
        Message::ToggleAll(true),
    ];
    let settings = [
        SettingsMessage::Offline(true),
        SettingsMessage::Offline(false),
        SettingsMessage::IncognitoAtStart(true),
        SettingsMessage::Notify(false),
        SettingsMessage::Notify(true),
    ];
    messages.extend(settings.into_iter().map(Message::Settings));
    let mut found = Vec::new();
    for message in messages {
        let (mut model, _) = Model::new(ViewOptions::default(), bonk_hal::Lang::En);
        let _ = model.update(Message::Settings(SettingsMessage::Open));
        for effect in model.update(message) {
            if let Effect::SaveSetting { key, value } | Effect::Relaunch { key, value } = effect {
                found.push((key, value));
            }
        }
    }
    found.extend(languages_from_the_menu());
    for message in ThemeChoice::ALL.map(SettingsMessage::Theme) {
        let (mut model, _) = Model::new(ViewOptions::default(), bonk_hal::Lang::En);
        let _ = model.update(Message::Settings(SettingsMessage::Open));
        for effect in model.update(Message::Settings(message)) {
            if let Effect::SaveSetting { key, value } | Effect::Relaunch { key, value } = effect {
                found.push((key, value));
            }
        }
    }
    found
}

#[test]
fn every_window_setting_is_accepted_by_bonk_config_set() -> Result<(), Box<dyn std::error::Error>> {
    let settings = window_settings();
    for key in [
        "lang",
        "theme",
        "network.offline",
        "notifications",
        "view.show_all",
        "view.show_internal",
    ] {
        assert!(
            settings.iter().any(|(k, _)| *k == key),
            "{key} never emitted: {settings:?}"
        );
    }
    for choice in bonk_ui::settings::LangChoice::ALL {
        let language = ("lang", choice.config_value());
        assert!(settings.contains(&language), "{language:?} never emitted");
    }
    let folder = std::env::temp_dir().join(format!("bonk-parity-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let config = folder.join("config.json");
    for (key, value) in settings {
        let args = bonk_ui::command::config_set_args(key, value);
        bonk_cli::check_args(&args)?;
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_bonk"))
            .args(&args)
            .env("BONK_CONFIG", &config)
            .output()?;
        assert!(
            output.status.success(),
            "bonk config set {key} {value} refused: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}
