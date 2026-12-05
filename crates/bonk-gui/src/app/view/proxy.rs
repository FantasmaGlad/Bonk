use iced::widget::{Column, Row, button, column, text, text_input};
use iced::{Element, Fill};

use bonk_net::Secret;
use bonk_ui::proxy::ProxyMessage;

use crate::theme;

use super::super::{App, Focus, Message};
use super::ring;
use super::settings::section;

fn proxy(message: ProxyMessage) -> Message {
    Message::Proxy(message)
}

impl App {
    pub(super) fn proxy_section(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let mut body = Column::new()
            .push(text(self.proxy_in_use()).size(14))
            .push(self.proxy_fields())
            .push(self.proxy_buttons())
            .spacing(8);
        if let Some(notice) = self.proxy_notice() {
            body = body.push(text(notice).size(13).color(theme::muted()));
        }
        if let Some(status) = self.proxy_status() {
            body = body.push(text(status).size(13));
        }
        section(
            lang.pick("Proxy relay", "Relais proxy"),
            lang.pick(
                "Every connection of Bonk goes through this proxy, from each start; if it does not answer, nothing leaves directly. socks5h://, http:// or https://, IPv4, [IPv6] or a name. The proxy resolves the names, so a proxy that only reaches IPv6 still works.",
                "Chaque connexion de Bonk passe par ce proxy, dès chaque démarrage ; s'il ne répond pas, rien ne part en direct. socks5h://, http:// ou https://, IPv4, [IPv6] ou un nom. Le proxy résout les noms : un proxy qui ne sort qu'en IPv6 fonctionne aussi.",
            ),
            body.into(),
        )
    }

    fn proxy_fields(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let editable = self.proxy_editable();
        let field = |placeholder: &str, value: &str| {
            text_input(placeholder, value)
                .padding(8)
                .size(14)
                .style(theme::input_style)
        };
        let address = field(
            lang.pick(
                "socks5h://host:port, http://host:port or https://host:port",
                "socks5h://hôte:port, http://hôte:port ou https://hôte:port",
            ),
            &self.proxy.address,
        )
        .on_input_maybe(editable.then_some(|text| proxy(ProxyMessage::Address(text))))
        .on_submit(proxy(ProxyMessage::Test));
        let user = field(
            lang.pick("User (optional)", "Utilisateur (facultatif)"),
            &self.proxy.user,
        )
        .on_input_maybe(editable.then_some(|text| proxy(ProxyMessage::User(text))));
        let password = field(
            lang.pick("Password (optional)", "Mot de passe (facultatif)"),
            self.proxy.password.expose(),
        )
        .secure(true)
        .on_input_maybe(
            editable.then_some(|text: String| proxy(ProxyMessage::Password(Secret::new(text)))),
        );
        column![address, Row::new().push(user).push(password).spacing(8)]
            .spacing(8)
            .width(Fill)
            .into()
    }

    fn proxy_buttons(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let has_draft = !self.proxy.address.trim().is_empty();
        let buttons = Row::new()
            .push(self.proxy_action(
                lang.pick("Test", "Tester"),
                self.proxy_testable().then_some(ProxyMessage::Test),
                Some(Focus::ProxyTest),
            ))
            .push(self.proxy_action(
                lang.pick("Save", "Enregistrer"),
                (self.proxy_editable() && has_draft).then_some(ProxyMessage::Save),
                Some(Focus::ProxySave),
            ))
            .spacing(8);
        self.removal_buttons(self.pause_button(buttons)).into()
    }

    fn proxy_action(
        &self,
        label: &'static str,
        message: Option<ProxyMessage>,
        focus: Option<Focus>,
    ) -> Element<'_, Message> {
        ring(
            button(text(label).size(14))
                .on_press_maybe(message.map(proxy))
                .padding([6, 14])
                .style(theme::card_button(false)),
            focus.is_some_and(|focus| self.has_focus(focus)),
        )
    }

    fn pause_button<'a>(&'a self, buttons: Row<'a, Message>) -> Row<'a, Message> {
        let lang = self.lang;
        match self.proxy_pause_switch() {
            Some(pause) => buttons.push(self.proxy_action(
                if pause {
                    lang.pick("Pause", "Mettre en pause")
                } else {
                    lang.pick("Resume", "Reprendre")
                },
                Some(ProxyMessage::TogglePause),
                Some(Focus::ProxyPause),
            )),
            None => buttons,
        }
    }

    fn removal_buttons<'a>(&'a self, buttons: Row<'a, Message>) -> Row<'a, Message> {
        let lang = self.lang;
        if self.proxy.confirm_remove {
            buttons
                .push(self.proxy_action(
                    lang.pick("Confirm removal", "Confirmer le retrait"),
                    Some(ProxyMessage::ConfirmRemove),
                    Some(Focus::ProxyRemove),
                ))
                .push(self.proxy_action(
                    lang.pick("Cancel", "Annuler"),
                    Some(ProxyMessage::CancelRemove),
                    None,
                ))
        } else if self.proxy_removable() {
            buttons.push(self.proxy_action(
                lang.pick("Remove", "Retirer"),
                Some(ProxyMessage::Remove),
                Some(Focus::ProxyRemove),
            ))
        } else {
            buttons
        }
    }
}
