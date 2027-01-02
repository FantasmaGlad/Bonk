// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{Column, button, checkbox, column, row, scrollable, text, toggler};
use iced::{Element, Fill};

use bonk_ui::settings::{LangChoice, SettingsMessage, ThemeChoice, privacy_label};

use crate::theme;

use super::super::navigation::SCREEN;
use super::super::{App, Focus, Message};
use super::{beside_the_scrollbar, ring};

fn option<'a>(
    label: &'a str,
    chosen: bool,
    message: Option<Message>,
    focused: bool,
) -> Element<'a, Message> {
    ring(
        button(text(label).size(14))
            .on_press_maybe(message)
            .padding([8, 16])
            .style(theme::card_button(chosen)),
        focused,
    )
}

pub(super) fn section<'a>(
    title: &'a str,
    note: &'a str,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    column![
        text(title).size(18),
        text(note).size(13).color(theme::muted()),
        body
    ]
    .spacing(8)
    .into()
}

impl App {
    pub(in crate::app) fn settings_page(
        &self,
        languages: &[LangChoice],
        narrow: bool,
    ) -> Element<'_, Message> {
        let lang = self.lang;
        let title = row![
            text(lang.pick("Settings", "Paramètres"))
                .size(28)
                .width(Fill),
            ring(
                button(text(lang.pick("Back", "Retour")).size(14))
                    .on_press(Message::Settings(SettingsMessage::Close))
                    .padding([6, 14])
                    .style(theme::card_button(false)),
                self.has_focus(Focus::CloseSettings),
            ),
        ]
        .align_y(iced::Center);
        let sections = column![
            self.language_section(languages),
            self.theme_section(),
            self.disks_section(),
            self.network_section(),
            self.incognito_section(),
            self.proxy_section(),
            self.notify_section(),
            self.about_section()
        ]
        .spacing(28)
        .padding(beside_the_scrollbar(narrow, 0.0));
        column![title, scrollable(sections).id(SCREEN).height(Fill)]
            .spacing(20)
            .into()
    }

    fn language_section(&self, languages: &[LangChoice]) -> Element<'_, Message> {
        let title = self.lang.pick("Language", "Langue");
        section(title, self.relaunch_note(), self.language_menu(languages))
    }

    fn theme_section(&self) -> Element<'_, Message> {
        let choices = ThemeChoice::ALL.map(|choice| {
            option(
                choice.label(self.lang),
                choice == self.theme_choice,
                self.can_relaunch()
                    .then_some(Message::Settings(SettingsMessage::Theme(choice))),
                self.has_focus(Focus::Theme(choice)),
            )
        });
        let title = self.lang.pick("Theme", "Thème");
        section(title, self.relaunch_note(), row(choices).spacing(8).into())
    }

    fn disks_section(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let boxes = [
            (
                self.show_internal,
                lang.pick("Internal non-system disks", "Disques internes non système"),
                Message::ToggleInternal as fn(bool) -> Message,
                Focus::Internal,
            ),
            (
                self.allow_virtual,
                lang.pick("Virtual disks (test mode)", "Disques virtuels (mode test)"),
                Message::ToggleVirtual,
                Focus::Virtual,
            ),
            (
                self.show_all,
                lang.pick(
                    "Also show excluded disks",
                    "Afficher aussi les disques écartés",
                ),
                Message::ToggleAll,
                Focus::All,
            ),
        ];
        let rows = boxes.map(|(on, label, message, focus)| {
            ring(
                checkbox(on)
                    .label(label)
                    .on_toggle(message)
                    .size(18)
                    .style(theme::checkbox_style),
                self.has_focus(focus),
            )
        });
        section(
            lang.pick("Disks", "Disques"),
            lang.pick(
                "For experts: the safety filter still refuses system disks.",
                "Pour les experts : le filtre de sécurité refuse toujours les disques système.",
            ),
            Column::with_children(rows).spacing(4).into(),
        )
    }

    fn network_section(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let switch = toggler(self.offline)
            .label(lang.pick("Offline mode", "Mode hors ligne"))
            .on_toggle(|on| Message::Settings(SettingsMessage::Offline(on)))
            .size(20);
        section(
            lang.pick("Network", "Réseau"),
            lang.pick(
                "Never connect to the Internet: the catalog is hidden and only image files on this computer can be written.",
                "Ne jamais se connecter à Internet : le catalogue est masqué, seules les images présentes sur cet ordinateur s'écrivent.",
            ),
            ring(switch, self.has_focus(Focus::Offline)),
        )
    }

    fn notify_section(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let switch = toggler(self.notify)
            .label(lang.pick(
                "Show the progress in notifications",
                "Suivre la progression dans les notifications",
            ))
            .on_toggle(|on| Message::Settings(SettingsMessage::Notify(on)))
            .size(20);
        section(
            lang.pick("Notifications", "Notifications"),
            lang.pick(
                "Each step of a write, then its end, in the system's notifications: download, image check, writing, verification. Nothing leaves this computer.",
                "Chaque étape d'une écriture, puis sa fin, dans les notifications du système : téléchargement, contrôle de l'image, écriture, relecture. Rien ne quitte cet ordinateur.",
            ),
            ring(switch, self.has_focus(Focus::Notify)),
        )
    }

    fn about_section(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let policy = button(text(privacy_label(lang)).size(14))
            .on_press(Message::Settings(SettingsMessage::Privacy))
            .padding([8, 16])
            .style(theme::card_button(false));
        section(
            lang.pick("About", "À propos"),
            lang.pick(
                concat!(
                    "Bonk ",
                    env!("CARGO_PKG_VERSION"),
                    ", under the MIT license. In a terminal, this program followed by \"licenses\" prints the licenses of the third-party software; each release also gives them in a file."
                ),
                concat!(
                    "Bonk ",
                    env!("CARGO_PKG_VERSION"),
                    ", sous licence MIT. Dans un terminal, ce programme suivi de « licenses » affiche les licences des logiciels tiers ; chaque version les donne aussi dans un fichier."
                ),
            ),
            ring(policy, self.has_focus(Focus::Privacy)),
        )
    }

    fn incognito_section(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let switch = toggler(self.incognito_at_start)
            .label(lang.pick("Start in incognito", "Démarrer en mode incognito"))
            .on_toggle_maybe(
                self.can_start_incognito()
                    .then_some(|on| Message::Settings(SettingsMessage::IncognitoAtStart(on))),
            )
            .size(20);
        section(
            lang.pick("Incognito", "Incognito"),
            lang.pick(
                "From the next start, everything goes through a local Tor (Tor Browser open and connected, or the tor service); until it answers, nothing reaches the network. The round button still turns it off. Available once a Tor answers.",
                "Dès le prochain démarrage, tout passe par un Tor local (navigateur Tor ouvert et connecté, ou service tor) ; tant qu'il ne répond pas, rien ne part sur le réseau. Le bouton rond le coupe toujours. Disponible quand un Tor répond.",
            ),
            ring(switch, self.has_focus(Focus::IncognitoAtStart)),
        )
    }
}
