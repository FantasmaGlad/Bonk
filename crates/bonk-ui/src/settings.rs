use bonk_hal::Lang;

use crate::model::{Effect, Effects, Focus, Model, WriteState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    #[default]
    Main,
    Settings,
    Library,
    Catalog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LangChoice {
    #[default]
    System,
    En,
    Fr,
}

/// `System` follows the machine at each start; the theme never changes while the window runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl LangChoice {
    pub const ALL: [Self; 3] = [Self::System, Self::En, Self::Fr];

    #[must_use]
    pub fn config_value(self) -> &'static str {
        match self {
            Self::System => "auto",
            Self::En => "en",
            Self::Fr => "fr",
        }
    }

    #[must_use]
    pub fn from_lang(lang: Option<Lang>) -> Self {
        match lang {
            None => Self::System,
            Some(Lang::En) => Self::En,
            Some(Lang::Fr) => Self::Fr,
        }
    }

    /// Each language is named in itself: findable without reading the other.
    #[must_use]
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::System => lang.pick("System language", "Langue du système"),
            Self::En => "English",
            Self::Fr => "Français",
        }
    }
}

impl ThemeChoice {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    #[must_use]
    pub fn config_value(self) -> &'static str {
        match self {
            Self::System => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    #[must_use]
    pub fn from_config(value: Option<&str>) -> Self {
        match value {
            Some("light") => Self::Light,
            Some("dark") => Self::Dark,
            _ => Self::System,
        }
    }

    #[must_use]
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::System => lang.pick("System theme", "Thème du système"),
            Self::Light => lang.pick("Light", "Clair"),
            Self::Dark => lang.pick("Dark", "Sombre"),
        }
    }

    /// `system` is asked only for [`Self::System`]; without an answer, light.
    #[must_use]
    pub fn is_dark(self, system: impl FnOnce() -> Option<bool>) -> bool {
        match self {
            Self::Light => false,
            Self::Dark => true,
            Self::System => system().unwrap_or(false),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsMessage {
    Open,
    Close,
    Language(LangChoice),
    Theme(ThemeChoice),
    Offline(bool),
    IncognitoAtStart(bool),
    Notify(bool),
}

impl Model {
    /// A relaunch would end the drive work running.
    #[must_use]
    pub fn can_relaunch(&self) -> bool {
        !matches!(self.write, WriteState::Running { .. }) && !self.vault.is_busy()
    }

    #[must_use]
    pub fn relaunch_note(&self) -> &'static str {
        if self.can_relaunch() {
            self.lang.pick(
                "Bonk restarts at once to apply it.",
                "Bonk redémarre aussitôt pour l'appliquer.",
            )
        } else {
            self.lang.pick(
                "Unavailable while a drive is being written.",
                "Indisponible pendant l'écriture d'une clé.",
            )
        }
    }

    pub fn apply_settings(&mut self, message: SettingsMessage) -> Effects {
        match message {
            SettingsMessage::Open => {
                self.screen = Screen::Settings;
                self.focus = Some(Focus::CloseSettings);
                Vec::new()
            }
            SettingsMessage::Close => {
                self.screen = Screen::Main;
                self.focus = Some(Focus::Settings);
                Vec::new()
            }
            SettingsMessage::Language(choice) => {
                self.focus = Some(Focus::Language(choice));
                if choice == self.lang_choice || !self.can_relaunch() {
                    return Vec::new();
                }
                self.lang_choice = choice;
                vec![Effect::Relaunch {
                    key: "lang",
                    value: choice.config_value(),
                }]
            }
            SettingsMessage::Theme(choice) => {
                self.focus = Some(Focus::Theme(choice));
                if choice == self.theme_choice || !self.can_relaunch() {
                    return Vec::new();
                }
                self.theme_choice = choice;
                vec![Effect::Relaunch {
                    key: "theme",
                    value: choice.config_value(),
                }]
            }
            SettingsMessage::Offline(on) => self.set_offline(on),
            SettingsMessage::IncognitoAtStart(on) => {
                self.focus = Some(Focus::IncognitoAtStart);
                if on && !self.can_start_incognito() {
                    return Vec::new();
                }
                self.incognito_at_start = on;
                vec![Effect::SaveSetting {
                    key: "network.incognito",
                    value: if on { "true" } else { "false" },
                }]
            }
            SettingsMessage::Notify(on) => {
                self.focus = Some(Focus::Notify);
                self.notify = on;
                vec![Effect::SaveSetting {
                    key: "notifications",
                    value: if on { "true" } else { "false" },
                }]
            }
        }
    }

    fn set_offline(&mut self, on: bool) -> Effects {
        self.focus = Some(Focus::Offline);
        self.offline = on;
        let mut effects = vec![Effect::SaveSetting {
            key: "network.offline",
            value: if on { "true" } else { "false" },
        }];
        if on {
            self.use_tor = false;
            if self.screen == Screen::Catalog {
                self.screen = Screen::Main;
            }
            self.catalog = crate::catalog::CatalogState::NotLoaded;
            self.menu_open = false;
            self.menu_filter = crate::catalog::MenuFilter::default();
            self.requested = None;
            self.advanced = true;
        } else {
            effects.extend(self.load_menu());
        }
        effects
    }

    #[must_use]
    pub fn settings_focus_order(&self) -> Vec<Focus> {
        let mut order = vec![Focus::CloseSettings];
        order.extend(LangChoice::ALL.map(Focus::Language));
        order.extend(ThemeChoice::ALL.map(Focus::Theme));
        order.extend([
            Focus::Internal,
            Focus::Virtual,
            Focus::All,
            Focus::Offline,
            Focus::IncognitoAtStart,
            Focus::ProxyTest,
            Focus::ProxySave,
        ]);
        if self.proxy_pause_switch().is_some() {
            order.push(Focus::ProxyPause);
        }
        if self.proxy_removable() {
            order.push(Focus::ProxyRemove);
        }
        order.push(Focus::Notify);
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::ViewOptions;
    use crate::model::Message;

    fn model() -> Model {
        Model::new(ViewOptions::default(), Lang::En).0
    }

    #[test]
    fn changing_language_saves_then_restarts() {
        let mut model = model();
        let _ = model.update(Message::Settings(SettingsMessage::Open));
        assert_eq!(model.screen, Screen::Settings);
        let effects = model.update(Message::Settings(SettingsMessage::Language(LangChoice::Fr)));
        assert_eq!(
            effects,
            [Effect::Relaunch {
                key: "lang",
                value: "fr"
            }]
        );
        assert!(
            model
                .update(Message::Settings(SettingsMessage::Language(LangChoice::Fr)))
                .is_empty()
        );
    }

    #[test]
    fn no_restart_during_a_write() {
        let mut model = model();
        model.write = WriteState::Running {
            disk_id: "usb-a".to_owned(),
            pid: None,
            phase: bonk_core::write::Phase::Write,
            done: 0,
            total: None,
            rate: 0.0,
        };
        assert!(!model.can_relaunch());
        assert!(
            model
                .update(Message::Settings(SettingsMessage::Theme(ThemeChoice::Dark)))
                .is_empty()
        );
        assert_eq!(model.theme_choice, ThemeChoice::System);
    }

    #[test]
    fn system_is_asked_only_for_the_system_theme() {
        let never = || -> Option<bool> { unreachable!("system asked for a fixed theme") };
        assert!(!ThemeChoice::Light.is_dark(never));
        assert!(ThemeChoice::Dark.is_dark(never));
        assert!(ThemeChoice::System.is_dark(|| Some(true)));
        assert!(!ThemeChoice::System.is_dark(|| Some(false)));
    }

    #[test]
    fn without_a_system_answer_the_theme_is_light() {
        assert!(!ThemeChoice::System.is_dark(|| None));
    }

    #[test]
    fn offline_mode_cuts_the_catalog_and_refuses_web_urls() {
        let draft = || WriteState::Draft {
            disk_id: "usb-a".to_owned(),
            image: String::new(),
            hash: String::new(),
            raw: false,
            mbr: true,
            opened: std::time::Instant::now(),
        };
        let mut model = model();
        model.write = draft();
        let effects = model.update(Message::Settings(SettingsMessage::Offline(true)));
        assert_eq!(
            effects,
            [Effect::SaveSetting {
                key: "network.offline",
                value: "true"
            }]
        );
        assert!(model.advanced, "the local image stays the only way");
        assert!(model.request_image("debian-13".to_owned()).is_empty());
        assert!(model.requested.is_none());
        assert!(model.refuses_address(" HTTPS://example.org/a.iso"));
        assert!(!model.refuses_address("/home/u/a.iso"));
        let _ = model.update(Message::CatalogLoaded(Ok(crate::catalog::Shelf::default())));
        assert!(
            matches!(model.catalog, crate::catalog::CatalogState::NotLoaded),
            "a read started before the switch is not taken up"
        );

        let effects = model.update(Message::Settings(SettingsMessage::Offline(false)));
        assert!(
            effects.contains(&Effect::LoadCatalog { proxy: None }),
            "back online, the menu reads again"
        );
        assert!(!model.refuses_address("https://example.org/a.iso"));
    }

    #[test]
    fn offline_from_startup() {
        let options = ViewOptions {
            offline: true,
            ..ViewOptions::default()
        };
        let mut model = Model::new(options, Lang::Fr).0;
        assert!(model.offline && model.advanced);
        model.write = WriteState::Draft {
            disk_id: "usb-a".to_owned(),
            image: String::new(),
            hash: String::new(),
            raw: false,
            mbr: true,
            opened: std::time::Instant::now(),
        };
        assert!(model.load_menu().is_empty());
    }

    #[test]
    fn configuration_values() {
        for choice in ThemeChoice::ALL {
            assert_eq!(
                ThemeChoice::from_config(Some(choice.config_value())),
                choice
            );
        }
        assert_eq!(ThemeChoice::from_config(Some("blue")), ThemeChoice::System);
        assert_eq!(LangChoice::from_lang(Some(Lang::Fr)).config_value(), "fr");
        assert_eq!(LangChoice::from_lang(None), LangChoice::System);
    }
}
