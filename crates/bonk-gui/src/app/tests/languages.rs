// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::settings::{LangChoice, SettingsMessage};

use super::*;

const SYSTEM: &str = "Langue du système (Français)";
pub(super) const SMALLEST: Size = Size::new(480.0, 480.0);

fn settings_page() -> App {
    let mut app = loaded(sample());
    let _ = app.update(Message::Settings(SettingsMessage::Open));
    app
}

fn click(app: &mut App, label: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut simulator = Simulator::new(app.view());
    simulator.click(label)?;
    let messages: Vec<Message> = simulator.into_messages().collect();
    for message in messages {
        let _ = app.update(message);
    }
    Ok(())
}

fn writing(app: &mut App) {
    app.write = WriteState::Running {
        disk_id: "usb-key".to_owned(),
        pid: None,
        phase: Phase::Write,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    };
}

#[test]
fn a_window_under_test_starts_no_program() {
    for app in [App::default(), settings_page()] {
        assert!(std::process::Command::new(&app.program).spawn().is_err());
    }
}

#[test]
fn the_window_keeps_the_system_language_behind_the_chosen_one() {
    for (chosen, shown, system, label) in [
        (None, Lang::Fr, Lang::Fr, "Langue du système (Français)"),
        (
            Some(Lang::En),
            Lang::En,
            Lang::Fr,
            "System language (Français)",
        ),
        (
            Some(Lang::Fr),
            Lang::Fr,
            Lang::En,
            "Langue du système (English)",
        ),
    ] {
        let start = Start {
            lang: chosen,
            ..Start::default()
        };
        let (app, _) = App::started(start, system, PathBuf::new());
        assert_eq!(app.lang, shown);
        assert_eq!(app.language_label(LangChoice::System), label);
    }
}

#[test]
fn a_click_opens_the_languages_and_another_closes_them() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = settings_page();
    assert!(shows(&app, SYSTEM));
    assert!(!shows(&app, "English") && !shows(&app, "Français"));
    click(&mut app, SYSTEM)?;
    assert!(app.languages_open);
    for choice in LangChoice::ALL {
        assert!(shows(&app, &app.language_label(choice)), "{choice:?}");
    }
    click(&mut app, SYSTEM)?;
    assert!(!app.languages_open && !shows(&app, "English"));
    Ok(())
}

#[test]
fn a_click_on_a_language_chooses_it() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = settings_page();
    click(&mut app, SYSTEM)?;
    click(&mut app, "English")?;
    assert_eq!(app.lang_choice, LangChoice::En);
    assert!(shows(&app, "English") && !shows(&app, "Français"));
    Ok(())
}

#[test]
fn keys_alone_choose_a_language() {
    let mut app = loaded(sample());
    let key = |app: &mut App, named: Named| {
        let message = map_key(&Key::Named(named), keyboard::Modifiers::empty(), false);
        let _ = app.update(message.unwrap_or(Message::Tick));
    };
    while app.focus != Some(Focus::Settings) {
        key(&mut app, Named::Tab);
    }
    key(&mut app, Named::Enter);
    key(&mut app, Named::Tab);
    key(&mut app, Named::Space);
    assert!(shows(&app, "English"));
    key(&mut app, Named::Escape);
    assert!(!shows(&app, "English") && shows(&app, "Paramètres"));
    key(&mut app, Named::Enter);
    key(&mut app, Named::ArrowDown);
    key(&mut app, Named::Enter);
    assert_eq!(app.lang_choice, LangChoice::En);
    assert_eq!(app.focus, Some(Focus::LanguageMenu));
}

#[test]
fn a_write_turns_the_menu_off_and_the_note_says_why() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = settings_page();
    writing(&mut app);
    assert!(shows(
        &app,
        "Indisponible jusqu'à la fin du transfert en cours."
    ));
    click(&mut app, SYSTEM)?;
    assert!(!app.languages_open && !shows(&app, "English"));
    Ok(())
}

#[test]
fn the_smallest_window_cuts_nothing_of_the_menu() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = settings_page();
    let _ = app.update(Message::Settings(SettingsMessage::ToggleLanguages));
    let view = || Simulator::with_size(iced::Settings::default(), SMALLEST, app.view());
    for label in [SYSTEM, "English", "Français"] {
        let found = view().find(label)?;
        let shown = found.visible_bounds().map(|shown| shown.size());
        let whole = found.bounds().size();
        assert!(
            shown.is_some_and(|shown| (whole.width - shown.width).abs() < 0.01
                && (whole.height - shown.height).abs() < 0.01),
            "{label}: {shown:?} of {whole:?}"
        );
    }
    Ok(())
}

const SEVEN: [LangChoice; 7] = [
    LangChoice::System,
    LangChoice::Fr,
    LangChoice::Fr,
    LangChoice::Fr,
    LangChoice::Fr,
    LangChoice::Fr,
    LangChoice::En,
];

fn page_of_seven(app: &App) -> iced::Element<'_, Message> {
    iced::widget::container(app.settings_page(&SEVEN, true))
        .padding(20)
        .into()
}

#[test]
fn seven_languages_fit_the_smallest_window() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = settings_page();
    let _ = app.update(Message::Settings(SettingsMessage::ToggleLanguages));
    let middle = |label: &str| -> Result<f32, Box<dyn std::error::Error>> {
        let view = page_of_seven(&app);
        let found = Simulator::with_size(iced::Settings::default(), SMALLEST, view).find(label)?;
        Ok(found.bounds().center_y())
    };
    let (second, last) = (middle("Français")?, middle("English")?);
    let row = (last - second) / 5.0;
    assert!((32.0..=36.0).contains(&row), "a row of {row}");
    let bottom = SMALLEST.height - 20.0;
    assert!(
        last + row / 2.0 <= bottom,
        "the last row ends under {bottom}"
    );
    Ok(())
}

pub(super) fn captures(dir: &std::path::Path) -> Capture {
    for lang in [Lang::En, Lang::Fr] {
        let mut app = settings_page();
        (app.lang, app.system_lang) = (lang, lang);
        for state in ["closed", "open"] {
            for palette in ["light", "dark"] {
                let name = format!(
                    "window-languages-{}-{state}-{palette}",
                    lang.pick("en", "fr")
                );
                crate::theme::palette_tests::draw_with(palette, || {
                    capture(&app, 640.0, dir, &name)
                })?;
            }
            let _ = app.update(Message::Settings(SettingsMessage::ToggleLanguages));
        }
    }
    let mut app = settings_page();
    let _ = app.update(Message::Settings(SettingsMessage::ToggleLanguages));
    capture_a(&app, SMALLEST, dir, "window-languages-smallest")?;
    Simulator::with_size(iced::Settings::default(), SMALLEST, page_of_seven(&app))
        .snapshot(&crate::theme::bonk())?
        .matches_image(dir.join("window-languages-seven"))?;
    let _ = app.update(Message::Nav(Nav::Down));
    capture_a(&app, SMALLEST, dir, "window-languages-focus-apart")?;
    app.focus = Some(Focus::LanguageMenu);
    capture_a(&app, SMALLEST, dir, "window-languages-button-focus")?;
    let mut app = settings_page();
    writing(&mut app);
    capture(&app, 640.0, dir, "window-languages-writing")
}
