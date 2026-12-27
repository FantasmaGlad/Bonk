// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::model::{Effect, Effects, Focus, Model, Nav};
use crate::settings::{LangChoice, Screen};

impl Model {
    #[must_use]
    pub fn language_label(&self, choice: LangChoice) -> String {
        let label = choice.label(self.lang);
        if choice != LangChoice::System {
            return label.to_owned();
        }
        let found = LangChoice::from_lang(Some(self.system_lang)).label(self.lang);
        format!("{label} ({found})")
    }

    pub(crate) fn toggle_languages(&mut self) -> Effects {
        if self.languages_open || !self.can_relaunch() {
            return self.close_languages();
        }
        self.languages_open = true;
        self.focus = Some(Focus::Language(self.lang_choice));
        Vec::new()
    }

    pub(crate) fn close_languages(&mut self) -> Effects {
        self.languages_open = false;
        self.focus = Some(Focus::LanguageMenu);
        Vec::new()
    }

    pub(crate) fn set_language(&mut self, choice: LangChoice) -> Effects {
        self.close_languages();
        if choice == self.lang_choice || !self.can_relaunch() {
            return Vec::new();
        }
        self.lang_choice = choice;
        vec![Effect::Relaunch {
            key: "lang",
            value: choice.config_value(),
        }]
    }

    pub(crate) fn languages_focus_order(&self) -> Vec<Focus> {
        let mut order = vec![Focus::LanguageMenu];
        if self.languages_open {
            order.extend(LangChoice::ALL.map(Focus::Language));
        }
        order
    }

    pub(crate) fn navigate_languages(&mut self, nav: Nav) -> Option<Effects> {
        if !self.languages_open {
            return None;
        }
        let order = self.languages_focus_order();
        let current = order
            .iter()
            .position(|item| Some(item) == self.focus.as_ref());
        let target = match (nav, current) {
            (Nav::Escape, _) => return Some(self.close_languages()),
            (Nav::Up, Some(index)) => index.saturating_sub(1).max(1),
            (Nav::Down, Some(index)) => (index + 1).min(order.len() - 1),
            _ => return None,
        };
        self.focus = order.into_iter().nth(target);
        Some(Vec::new())
    }

    pub(crate) fn close_stale_languages(&mut self) {
        let shown = self.screen == Screen::Settings;
        let left = !matches!(
            self.focus,
            None | Some(Focus::LanguageMenu | Focus::Language(_))
        );
        if !self.languages_open || (shown && !left && self.can_relaunch()) {
            return;
        }
        self.languages_open = false;
        if matches!(self.focus, Some(Focus::Language(_))) {
            self.focus = shown.then_some(Focus::LanguageMenu);
        }
    }
}

#[cfg(test)]
mod tests {
    use bonk_hal::Lang;

    use super::*;
    use crate::command::ViewOptions;
    use crate::model::{Message, WriteState};
    use crate::settings::{SettingsMessage, ThemeChoice};
    use crate::vault::{VaultAction, VaultState};

    fn settings_page() -> Model {
        let mut model = Model::new(ViewOptions::default(), Lang::Fr).0;
        send(&mut model, SettingsMessage::Open);
        model
    }

    fn send(model: &mut Model, message: SettingsMessage) -> Effects {
        model.update(Message::Settings(message))
    }

    fn press(model: &mut Model, nav: Nav) -> Effects {
        model.update(Message::Nav(nav))
    }

    fn opened() -> Model {
        let mut model = settings_page();
        send(&mut model, SettingsMessage::ToggleLanguages);
        assert!(model.languages_open);
        model
    }

    fn listed(model: &Model) -> Vec<LangChoice> {
        model
            .focus_order()
            .into_iter()
            .filter_map(|focus| match focus {
                Focus::Language(choice) => Some(choice),
                _ => None,
            })
            .collect()
    }

    fn assert_closed_on_the_button(model: &Model) {
        assert!(!model.languages_open);
        assert_eq!(model.focus, Some(Focus::LanguageMenu));
        assert!(model.focus_order().contains(&Focus::LanguageMenu));
        assert!(listed(model).is_empty());
    }

    fn start_writing(model: &mut Model) {
        model.write = WriteState::Running {
            disk_id: "usb-a".to_owned(),
            pid: None,
            phase: bonk_core::write::Phase::Write,
            done: 0,
            total: None,
            rate: 0.0,
            copy: None,
        };
    }

    #[test]
    fn closed_the_button_stands_for_every_language() {
        let mut model = settings_page();
        press(&mut model, Nav::Next);
        assert_closed_on_the_button(&model);
        press(&mut model, Nav::Next);
        assert_eq!(model.focus, Some(Focus::Theme(ThemeChoice::System)));
    }

    #[test]
    fn opening_lists_all_languages_and_focuses_the_current_one() {
        for current in LangChoice::ALL {
            let mut model = settings_page();
            model.lang_choice = current;
            press(&mut model, Nav::Next);
            assert!(press(&mut model, Nav::Activate).is_empty());
            assert!(model.languages_open);
            assert_eq!(listed(&model), LangChoice::ALL);
            assert_eq!(model.focus, Some(Focus::Language(current)));
        }
    }

    #[test]
    fn arrows_stay_in_the_open_list() {
        let mut model = opened();
        press(&mut model, Nav::Up);
        assert_eq!(model.focus, Some(Focus::Language(LangChoice::System)));
        for expected in [LangChoice::En, LangChoice::Fr, LangChoice::Fr] {
            press(&mut model, Nav::Down);
            assert_eq!(model.focus, Some(Focus::Language(expected)));
        }
        press(&mut model, Nav::Up);
        assert_eq!(model.focus, Some(Focus::Language(LangChoice::En)));
        model.focus = Some(Focus::LanguageMenu);
        press(&mut model, Nav::Down);
        assert_eq!(model.focus, Some(Focus::Language(LangChoice::System)));
    }

    #[test]
    fn tab_goes_from_the_button_through_the_languages_to_the_theme() {
        let mut model = opened();
        model.focus = Some(Focus::LanguageMenu);
        for expected in LangChoice::ALL.map(Focus::Language) {
            press(&mut model, Nav::Next);
            assert_eq!(model.focus, Some(expected));
        }
        press(&mut model, Nav::Next);
        assert_eq!(model.focus, Some(Focus::Theme(ThemeChoice::System)));
        assert!(!model.languages_open);
        press(&mut model, Nav::Previous);
        assert_eq!(model.focus, Some(Focus::LanguageMenu));

        let mut model = opened();
        model.focus = Some(Focus::LanguageMenu);
        press(&mut model, Nav::Previous);
        assert_eq!(model.focus, Some(Focus::CloseSettings));
        assert!(!model.languages_open);
    }

    #[test]
    fn enter_picks_the_focused_language_and_closes_the_list() {
        let mut model = opened();
        press(&mut model, Nav::Down);
        assert_eq!(
            press(&mut model, Nav::Activate),
            [Effect::Relaunch {
                key: "lang",
                value: "en"
            }]
        );
        assert_eq!(model.lang_choice, LangChoice::En);
        assert_closed_on_the_button(&model);
    }

    #[test]
    fn picking_the_current_language_closes_without_a_restart() {
        let mut model = opened();
        assert!(press(&mut model, Nav::Activate).is_empty());
        assert_closed_on_the_button(&model);
        let mut model = opened();
        assert!(send(&mut model, SettingsMessage::Language(LangChoice::System)).is_empty());
        assert_closed_on_the_button(&model);
    }

    #[test]
    fn escape_closes_the_list_then_the_settings() {
        let mut model = opened();
        press(&mut model, Nav::Escape);
        assert_eq!(model.screen, Screen::Settings);
        assert_closed_on_the_button(&model);
        press(&mut model, Nav::Escape);
        assert_eq!(model.screen, Screen::Main);
    }

    #[test]
    fn a_second_click_closes_the_list() {
        let mut model = opened();
        assert!(send(&mut model, SettingsMessage::ToggleLanguages).is_empty());
        assert_closed_on_the_button(&model);
    }

    #[test]
    fn a_write_keeps_the_list_closed() {
        let mut model = settings_page();
        start_writing(&mut model);
        assert!(send(&mut model, SettingsMessage::ToggleLanguages).is_empty());
        assert_closed_on_the_button(&model);
        assert!(send(&mut model, SettingsMessage::Language(LangChoice::En)).is_empty());
        assert_eq!(model.lang_choice, LangChoice::System);
        assert_closed_on_the_button(&model);
    }

    #[test]
    fn a_write_that_starts_closes_the_open_list() {
        let mut model = opened();
        start_writing(&mut model);
        let _ = model.update(Message::Tick);
        assert_closed_on_the_button(&model);
    }

    #[test]
    fn a_vault_that_starts_closes_the_open_list() {
        let mut model = opened();
        model.vault = VaultState::Busy {
            disk_id: "usb-a".to_owned(),
            action: VaultAction::Prepare,
            pid: None,
            phase: None,
            done: 0,
            total: None,
            rate: 0.0,
        };
        assert!(!model.can_relaunch());
        assert!(send(&mut model, SettingsMessage::Language(LangChoice::En)).is_empty());
        assert_eq!(model.lang_choice, LangChoice::System);
        assert_closed_on_the_button(&model);
    }

    #[test]
    fn leaving_the_settings_closes_the_list() {
        let mut model = opened();
        send(&mut model, SettingsMessage::Close);
        assert!(!model.languages_open);
        assert_eq!(model.focus, Some(Focus::Settings));
        send(&mut model, SettingsMessage::Open);
        assert!(!model.languages_open);

        let mut model = opened();
        model.screen = Screen::Main;
        let _ = model.update(Message::Tick);
        assert!(!model.languages_open);
        assert_eq!(model.focus, None);
    }

    #[test]
    fn focus_is_always_on_something_visible() {
        let keys = [
            Nav::Next,
            Nav::Previous,
            Nav::Activate,
            Nav::Up,
            Nav::Down,
            Nav::Escape,
        ];
        for first in keys {
            for second in keys {
                for third in keys {
                    let mut model = opened();
                    for key in [first, second, third] {
                        press(&mut model, key);
                        let order = model.focus_order();
                        assert!(
                            model.focus.as_ref().is_none_or(|on| order.contains(on)),
                            "{first:?} {second:?} {third:?}: {:?}",
                            model.focus
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_system_language_says_which_one_it_is() {
        let mut model = settings_page();
        let labels = |model: &Model| LangChoice::ALL.map(|choice| model.language_label(choice));
        assert_eq!(
            labels(&model),
            ["Langue du système (Français)", "English", "Français"]
        );
        model.lang = Lang::En;
        assert_eq!(
            labels(&model),
            ["System language (Français)", "English", "Français"],
            "the system keeps its language when another one is shown"
        );
        model.system_lang = Lang::En;
        assert_eq!(
            model.language_label(LangChoice::System),
            "System language (English)"
        );
    }
}
