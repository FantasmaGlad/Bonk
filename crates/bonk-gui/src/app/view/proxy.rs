// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{Column, Row, column, text};
use iced::{Element, Fill};

use bonk_net::Secret;
use bonk_ui::model::Model;
use bonk_ui::proxy::{ProxyLabels, ProxyMessage};

use crate::theme;

use super::super::{App, Focus, Message};
use super::field::field;
use super::ring;
use super::settings::section;

fn proxy(message: ProxyMessage) -> Message {
    Message::Proxy(message)
}

impl App {
    pub(super) fn proxy_section(&self) -> Element<'_, Message> {
        let labels = self.proxy_labels();
        let mut body = Column::new()
            .push(text(self.proxy_in_use()).size(14))
            .push(self.proxy_fields(&labels))
            .push(self.proxy_buttons())
            .spacing(8);
        if let Some(notice) = self.proxy_notice() {
            body = body.push(text(notice).size(13).color(theme::muted()));
        }
        if let Some(status) = self.proxy_status() {
            body = body.push(text(status).size(13));
        }
        section(labels.title, labels.description, body.into())
    }

    fn proxy_fields(&self, labels: &ProxyLabels) -> Element<'_, Message> {
        let editable = self.proxy_editable();
        let address = field(&Focus::ProxyAddress, labels.address, &self.proxy.address)
            .on_input_maybe(editable.then_some(|text| proxy(ProxyMessage::Address(text))))
            .on_submit(proxy(ProxyMessage::Test));
        let user = field(&Focus::ProxyUser, labels.user, &self.proxy.user)
            .on_input_maybe(editable.then_some(|text| proxy(ProxyMessage::User(text))));
        let password = field(
            &Focus::ProxyPassword,
            labels.password,
            self.proxy.password.expose(),
        )
        .secure(true)
        .on_input_maybe(
            editable.then_some(|text: String| proxy(ProxyMessage::Password(Secret::new(text)))),
        );
        let login = Row::new()
            .push(ring(user, self.has_focus(Focus::ProxyUser)))
            .push(ring(password, self.has_focus(Focus::ProxyPassword)));
        column![ring(address, self.has_focus(Focus::ProxyAddress)), login]
            .width(Fill)
            .into()
    }

    fn proxy_buttons(&self) -> Element<'_, Message> {
        Model::proxy_buttons(self)
            .into_iter()
            .fold(Row::new(), |row, button| {
                row.push(ring(
                    iced::widget::button(text(button.label).size(14))
                        .on_press_maybe(button.enabled.then(|| proxy(button.message)))
                        .padding([6, 14])
                        .style(theme::card_button(false)),
                    self.has_focus(button.focus),
                ))
            })
            .wrap()
            .into()
    }
}
