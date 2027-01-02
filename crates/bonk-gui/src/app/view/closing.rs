// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::closing::CloseDialog;
use iced::Element;
use iced::widget::{button, column, container, row, text};

use crate::theme;

use super::super::{App, Focus, Message};
use super::ring;

impl App {
    pub(super) fn closing_dialog<'a>(&self, dialog: CloseDialog) -> Element<'a, Message> {
        let choices = dialog.choices.map(|choices| {
            row![
                ring(
                    button(text(choices.keep_going).size(14))
                        .on_press(Message::KeepGoing)
                        .padding([6, 14])
                        .style(theme::primary_button),
                    self.has_focus(Focus::KeepGoing),
                ),
                ring(
                    button(text(choices.cancel).size(14))
                        .on_press(Message::CancelAndClose)
                        .padding([6, 14])
                        .style(theme::warn_button),
                    self.has_focus(Focus::CancelAndClose),
                ),
            ]
            .spacing(12)
            .wrap()
            .into()
        });
        let body = column![text(dialog.title).size(18), text(dialog.text).size(14)]
            .extend(choices)
            .spacing(12)
            .max_width(520);
        container(body).padding(20).style(theme::panel).into()
    }
}
