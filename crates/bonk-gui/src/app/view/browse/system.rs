// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{Column, button, column, row, scrollable, text};
use iced::{Element, Fill};

use bonk_ui::browse::{BrowseMessage, anyway_button, variant_facts};
use bonk_ui::catalog::{Choice, System, affiliation_note};

use crate::app::view::menu::sized_logo;
use crate::theme;

use super::super::super::navigation::SCREEN;
use super::super::super::{App, Focus, Message};
use super::super::{beside_the_scrollbar, reason, ring};

const PAGE_LOGO: f32 = 64.0;

impl App {
    pub(super) fn system_page<'a>(
        &'a self,
        system: &'a System,
        narrow: bool,
    ) -> Element<'a, Message> {
        let lang = self.lang;
        let back = ring(
            button(text(lang.pick("All systems", "Tous les systèmes")).size(14))
                .on_press(Message::Browse(BrowseMessage::CloseSystem))
                .padding([6, 14])
                .style(theme::link_button),
            self.has_focus(Focus::CloseSystem),
        );
        let head = row![
            sized_logo(system.icon.as_ref(), PAGE_LOGO),
            text(system.name.as_str()).size(24)
        ]
        .spacing(12)
        .align_y(iced::Center);
        let variants = system
            .choices
            .iter()
            .filter(|choice| self.keeps_choice(system, choice))
            .map(|choice| self.variant_row(choice));
        let list = Column::with_children(variants).spacing(8);
        let list = scrollable(list.padding(beside_the_scrollbar(narrow, 4.0)))
            .id(SCREEN)
            .height(Fill);
        let mut page = column![back, head].spacing(12);
        if let Some(owner) = &system.not_affiliated_with {
            page = page.push(
                text(affiliation_note(owner, lang))
                    .size(13)
                    .color(theme::muted()),
            );
        }
        if let Some(panel) = self.download_panel(system) {
            page = page.push(panel);
        }
        page = page.extend(self.download_refusal().map(reason));
        page.push(list).into()
    }

    fn variant_row<'a>(&'a self, choice: &'a Choice) -> Element<'a, Message> {
        let lang = self.lang;
        let about = column![
            text(format!("{} {}", choice.name, choice.title(lang))).size(14),
            text(variant_facts(choice, lang))
                .size(12)
                .color(theme::muted()),
        ]
        .spacing(2)
        .width(Fill);
        let action: Element<'a, Message> = match self.choice_note(choice) {
            None => self.variant_buttons(&choice.id),
            Some(note) if choice.downloads() => row![
                text(note).size(12).color(theme::muted()),
                self.download_button(&choice.id),
            ]
            .extend(
                self.offers_anyway(choice)
                    .then(|| self.anyway_button(&choice.id)),
            )
            .spacing(8)
            .align_y(iced::Center)
            .into(),
            Some(note) => text(note).size(12).color(theme::muted()).into(),
        };
        super::super::boxed(row![about, action].spacing(12).align_y(iced::Center).into())
    }

    fn variant_buttons<'a>(&self, id: &str) -> Element<'a, Message> {
        let lang = self.lang;
        let write = ring(
            button(text(lang.pick("Write this image", "Écrire cette image")).size(13))
                .on_press(Message::Browse(BrowseMessage::Write(id.to_owned())))
                .padding([6, 12])
                .style(theme::primary_button),
            self.has_focus(Focus::Variant(id.to_owned())),
        );
        row![self.download_button(id), write].spacing(8).into()
    }

    fn anyway_button<'a>(&self, id: &str) -> Element<'a, Message> {
        ring(
            button(text(anyway_button(self.support(), self.lang)).size(13))
                .on_press(Message::Browse(BrowseMessage::WriteAnyway(id.to_owned())))
                .padding([6, 12])
                .style(theme::card_button(false)),
            self.has_focus(Focus::Anyway(id.to_owned())),
        )
    }

    fn download_button<'a>(&self, id: &str) -> Element<'a, Message> {
        let free = self.download_hold().is_none();
        ring(
            button(text(self.lang.pick("Download", "Télécharger")).size(13))
                .on_press_maybe(
                    free.then(|| Message::Browse(BrowseMessage::Download(id.to_owned()))),
                )
                .padding([6, 12])
                .style(theme::card_button(false)),
            self.has_focus(Focus::Download(id.to_owned())),
        )
    }
}
