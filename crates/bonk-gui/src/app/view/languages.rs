// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{Column, button, column, container, image, row, space, text};
use iced::{Element, Fill};

use bonk_ui::settings::{LangChoice, SettingsMessage};

use crate::theme::{self, Glyph};

use super::super::{App, Focus, Message};
use super::stop;

const WIDTH: f32 = 360.0;
const GLYPH: f32 = 16.0;
const ROW: f32 = 34.0;
const RING: f32 = 6.0;
const GAP: f32 = 4.0;

impl App {
    pub(super) fn language_menu(&self, languages: &[LangChoice]) -> Element<'_, Message> {
        let list = self.languages_open.then(|| {
            let rows = languages.iter().map(|choice| self.language(*choice));
            container(Column::with_children(rows))
                .padding(3)
                .width(Fill)
                .style(theme::menu_panel)
        });
        container(
            column![self.language_button()]
                .extend(list.map(Element::from))
                .spacing(GAP),
        )
        .max_width(WIDTH)
        .padding(RING)
        .into()
    }

    fn language_button(&self) -> Element<'_, Message> {
        let c = theme::colors();
        let usable = self.can_relaunch();
        let arrow = if self.languages_open {
            Glyph::Fold
        } else {
            Glyph::Unfold
        };
        let line = row![
            text(self.language_label(self.lang_choice))
                .size(14)
                .width(Fill),
            image(theme::glyph(arrow, if usable { c.ink } else { c.muted }))
                .width(GLYPH)
                .height(GLYPH),
        ];
        let focused = self.has_focus(Focus::LanguageMenu);
        let button = button(line.spacing(8).align_y(iced::Center))
            .on_press_maybe(usable.then_some(Message::Settings(SettingsMessage::ToggleLanguages)))
            .width(Fill)
            .padding([8, 12])
            .style(theme::card(false, focused));
        stop(button, focused).into()
    }

    fn language(&self, choice: LangChoice) -> Element<'_, Message> {
        let chosen = choice == self.lang_choice;
        let mark: Element<'_, Message> = if chosen {
            image(theme::glyph(Glyph::Check, theme::colors().accent))
                .width(GLYPH)
                .height(GLYPH)
                .into()
        } else {
            space().width(GLYPH).height(GLYPH).into()
        };
        let focused = self.has_focus(Focus::Language(choice));
        let row = button(
            row![mark, text(self.language_label(choice)).size(14)]
                .spacing(8)
                .height(Fill)
                .align_y(iced::Center),
        )
        .on_press(Message::Settings(SettingsMessage::Language(choice)))
        .width(Fill)
        .height(ROW)
        .padding([0, 8])
        .style(theme::menu_row(chosen, focused));
        stop(row, focused).into()
    }
}
