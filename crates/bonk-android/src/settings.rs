// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::atomic::{AtomicBool, Ordering};

use bonk_hal::Lang;
use bonk_ui::model::{Message, Model};
use bonk_ui::settings::{LangChoice, Screen, SettingsMessage, ThemeChoice};
use bonk_ui::stop::Job;
use serde_json::{Value, json};

use crate::screen::{MODEL, lock};

pub(crate) fn message_of(input: &Value) -> Option<Message> {
    let value = input["value"].as_str();
    let settings = match input["action"].as_str()? {
        "open" => SettingsMessage::Open,
        "close" => SettingsMessage::Close,
        "language" => SettingsMessage::Language(
            LangChoice::ALL
                .into_iter()
                .find(|choice| Some(choice.config_value()) == value)?,
        ),
        "theme" => SettingsMessage::Theme(
            ThemeChoice::ALL
                .into_iter()
                .find(|choice| Some(choice.config_value()) == value)?,
        ),
        "offline" => SettingsMessage::Offline(value? == "true"),
        "incognito_at_start" => SettingsMessage::IncognitoAtStart(value? == "true"),
        "notifications" => SettingsMessage::Notify(value? == "true"),
        "privacy" => SettingsMessage::Privacy,
        _ => return None,
    };
    Some(Message::Settings(settings))
}

fn option(label: &str, action: &str, value: &str, chosen: bool) -> Value {
    json!({"label": label, "action": action, "value": value, "chosen": chosen})
}

fn choices(model: &Model) -> (Vec<Value>, Vec<Value>) {
    let lang = model.lang;
    let languages = LangChoice::ALL
        .map(|c| {
            option(
                &model.language_label(c),
                "language",
                c.config_value(),
                c == model.lang_choice,
            )
        })
        .into();
    let themes = ThemeChoice::ALL
        .map(|c| {
            option(
                c.label(lang),
                "theme",
                c.config_value(),
                c == model.theme_choice,
            )
        })
        .into();
    (languages, themes)
}

fn offline_note(model: &Model) -> String {
    if model.going_offline() {
        return model.route_line();
    }
    let note = model.lang.pick(
        "Never connect to the Internet: the catalog is hidden and only image files on this device can be written.",
        "Ne jamais se connecter à Internet : le catalogue est masqué, seules les images présentes sur cet appareil s'écrivent.",
    );
    note.to_owned()
}

pub(crate) fn state(model: &Model) -> Value {
    if model.screen != Screen::Settings {
        return Value::Null;
    }
    let lang = model.lang;
    let note = model.relaunch_note();
    let (languages, themes) = choices(model);
    json!({
        "title": lang.pick("Settings", "Paramètres"),
        "back": lang.pick("Back", "Retour"),
        "enabled": model.can_relaunch(),
        "sections": [
            {"title": lang.pick("Language", "Langue"), "note": note, "menu": true, "options": languages},
            {"title": lang.pick("Theme", "Thème"), "note": note, "menu": false, "options": themes},
        ],
        "disks_title": lang.pick("Disks", "Disques"),
        "show_all": model.show_all,
        "show_all_label": lang.pick("Also show excluded disks", "Afficher aussi les disques écartés"),
        "network_title": lang.pick("Network", "Réseau"),
        "offline": model.offline,
        "offline_label": lang.pick("Offline mode", "Mode hors ligne"),
        "offline_note": offline_note(model),
        "incognito_at_start": model.incognito_at_start,
        "incognito_available": model.can_start_incognito(),
        "incognito_label": lang.pick("Start in incognito", "Démarrer en mode incognito"),
        "incognito_note": lang.pick(
            "From the next start, everything goes through Orbot; until it answers, nothing reaches the network. The round button still turns it off. Available once Orbot runs.",
            "Dès le prochain démarrage, tout passe par Orbot ; tant qu'il ne répond pas, rien ne part sur le réseau. Le bouton rond le coupe toujours. Disponible quand Orbot tourne.",
        ),
        "proxy": crate::proxy::state(model),
        "notifications_title": lang.pick("Notifications", "Notifications"),
        "notify": model.notify,
        "notify_label": lang.pick("Show the progress in the notification", "Suivre la progression dans la notification"),
        "notify_note": lang.pick(
            "Each step of a write or a download, then its end. Turned off, Android still shows that Bonk is working, without the progress.",
            "Chaque étape d'une écriture ou d'un téléchargement, puis sa fin. Coupé, Android montre toujours que Bonk travaille, sans la progression.",
        ),
        "about": {
            "title": lang.pick("About", "À propos"),
            "privacy": bonk_ui::settings::privacy_label(lang),
            "licenses": lang.pick("Third-party licenses", "Licences des bibliothèques"),
            "licenses_title": lang.pick("Licenses", "Licences"),
        },
    })
}

static SESSION_STARTED: AtomicBool = AtomicBool::new(false);

pub fn start(
    lang: &str,
    theme: &str,
    system_french: bool,
    show_all: bool,
    offline: bool,
    incognito: bool,
    notify: bool,
) {
    let mut model = lock(&MODEL);
    set_language(&mut model, lang, system_french);
    model.theme_choice = ThemeChoice::from_config(Some(theme));
    model.show_all = show_all;
    model.offline = offline;
    model.advanced |= offline;
    model.incognito_at_start = incognito;
    if !SESSION_STARTED.swap(true, Ordering::SeqCst) {
        model.use_tor = incognito;
    }
    model.notify = notify;
}

fn set_language(model: &mut Model, lang: &str, system_french: bool) {
    model.lang_choice = LangChoice::ALL
        .into_iter()
        .find(|choice| choice.config_value() == lang)
        .unwrap_or_default();
    model.system_lang = if system_french { Lang::Fr } else { Lang::En };
    model.lang = match model.lang_choice.config_value() {
        "fr" => Lang::Fr,
        "en" => Lang::En,
        _ => model.system_lang,
    };
}

#[must_use]
pub fn notice(job: &str) -> String {
    notice_in(&lock(&MODEL), job)
}

pub(crate) fn notice_in(model: &Model, job: &str) -> String {
    let job = match job {
        "vault" => Job::Vault,
        "download" => Job::Download,
        _ => Job::Write,
    };
    model.notice_of(job).map_or_else(
        || "null".to_owned(),
        |notice| {
            json!({
                "title": notice.title,
                "body": notice.body,
                "percent": notice.percent,
                "last": notice.last,
            })
            .to_string()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use bonk_ui::command::ViewOptions;
    use bonk_ui::model::Effect;

    #[test]
    fn settings_page_says_what_is_chosen() {
        let mut model = Model::new(ViewOptions::default(), Lang::Fr).0;
        assert_eq!(state(&model), Value::Null);
        model.screen = Screen::Settings;
        model.theme_choice = ThemeChoice::Dark;
        let page = state(&model);
        assert_eq!(page["title"], "Paramètres");
        let chosen: Vec<&Value> = page["sections"][1]["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|option| option["chosen"] == true)
            .map(|option| &option["value"])
            .collect();
        assert_eq!(chosen, [&json!("dark")]);
    }

    #[test]
    fn languages_are_a_menu_and_the_theme_is_not() {
        let mut model = Model::new(ViewOptions::default(), Lang::Fr).0;
        model.screen = Screen::Settings;
        let page = state(&model);
        assert_eq!(page["sections"][0]["menu"], true);
        assert_eq!(page["sections"][1]["menu"], false);
        let shown = |field: &str| -> Vec<Value> {
            let options = page["sections"][0]["options"].as_array();
            options
                .into_iter()
                .flatten()
                .map(|option| option[field].clone())
                .collect()
        };
        assert_eq!(
            shown("value"),
            LangChoice::ALL.map(LangChoice::config_value)
        );
        assert_eq!(
            shown("label"),
            ["Langue du système (Français)", "English", "Français"]
        );
        assert_eq!(shown("chosen"), [true, false, false]);
    }

    #[test]
    fn the_system_language_is_known_behind_a_chosen_one() {
        let mut model = Model::new(ViewOptions::default(), Lang::En).0;
        for (saved, system_french, shown, system) in [
            ("auto", false, Lang::En, Lang::En),
            ("auto", true, Lang::Fr, Lang::Fr),
            ("fr", false, Lang::Fr, Lang::En),
            ("en", true, Lang::En, Lang::Fr),
        ] {
            set_language(&mut model, saved, system_french);
            assert_eq!(model.lang_choice.config_value(), saved);
            assert_eq!((model.lang, model.system_lang), (shown, system));
        }
        assert_eq!(
            model.language_label(LangChoice::System),
            "System language (Français)"
        );
    }

    #[test]
    fn notification_setting_goes_through_the_model() {
        let input = json!({"type": "settings", "action": "notifications", "value": "false"});
        assert!(matches!(
            message_of(&input),
            Some(Message::Settings(SettingsMessage::Notify(false)))
        ));
        let mut model = Model::new(ViewOptions::default(), Lang::Fr).0;
        model.notify = true;
        model.screen = Screen::Settings;
        assert_eq!(state(&model)["notify"], true);
    }

    #[test]
    fn privacy_policy_opens_in_the_language_of_the_screen() {
        for (lang, address) in [
            (Lang::En, "https://bonk-os.app/privacy/"),
            (Lang::Fr, "https://bonk-os.app/fr/privacy/"),
        ] {
            let mut model = Model::new(ViewOptions::default(), lang).0;
            let message = message_of(&json!({"type": "settings", "action": "privacy"}));
            let effects = message.map(|message| model.update(message));
            assert_eq!(effects, Some(vec![Effect::OpenLink(address)]));
        }
    }

    #[test]
    fn a_recreated_screen_keeps_the_incognito_of_the_session() {
        let created = |lang: &str| start(lang, "auto", false, false, false, false, true);
        created("en");
        assert!(!lock(&MODEL).use_tor);
        let orbot = Some("socks5h://127.0.0.1:9050".to_owned());
        for message in [Message::TorDetected(orbot), Message::ToggleTor(true)] {
            let _ = lock(&MODEL).update(message);
        }
        created("fr");
        let model = lock(&MODEL);
        assert!(model.incognito(), "a new language recreates the screen");
        assert_eq!(model.lang, Lang::Fr);
        assert!(!model.incognito_at_start);
    }

    #[test]
    fn unknown_choice_is_refused() {
        let input = json!({"type": "settings", "action": "theme", "value": "blue"});
        assert!(message_of(&input).is_none());
        for refused in [json!("xx"), json!("FR"), json!(""), Value::Null] {
            let input = json!({"type": "settings", "action": "language", "value": refused});
            assert!(message_of(&input).is_none(), "{input}");
        }
        let input = json!({"type": "settings", "action": "language", "value": "fr"});
        assert!(matches!(
            message_of(&input),
            Some(Message::Settings(SettingsMessage::Language(LangChoice::Fr)))
        ));
    }
}
