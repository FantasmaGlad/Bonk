// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{button, column, row, text};
use iced::{Element, Fill};

use crate::theme;

use super::super::{App, Focus, Message};
use super::ring;

const COPY_WIDTH: f32 = 80.0;

impl App {
    pub(super) fn command_bar(&self) -> Element<'_, Message> {
        let lang = self.lang;
        row![
            column![
                text(lang.pick("Equivalent command", "Commande équivalente"))
                    .size(13)
                    .color(theme::muted()),
                text(self.equivalents().join("\n"))
                    .size(13)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .font(theme::MONO),
            ]
            .width(Fill),
            ring(
                button(text(self.copy_button()).size(14).width(Fill).center())
                    .on_press(Message::Copy)
                    .width(COPY_WIDTH)
                    .padding([6, 14])
                    .style(theme::card_button(false)),
                self.has_focus(Focus::Copy),
            ),
        ]
        .spacing(8)
        .align_y(iced::Center)
        .into()
    }

    pub(super) fn requested_notice(&self) -> Option<Element<'_, Message>> {
        self.chosen_image_line()
            .map(|line| text(line).size(14).into())
    }
}
