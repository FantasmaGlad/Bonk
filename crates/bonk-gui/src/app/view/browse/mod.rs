// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod download;
mod filter;
mod system;

use iced::widget::{Row, button, column, row, scrollable, text};
use iced::{Element, Fill, Length};

use bonk_ui::browse::BrowseMessage;
use bonk_ui::catalog::{CatalogState, System};

use crate::app::view::menu::sized_logo;
use crate::theme;

use super::super::navigation::SCREEN;
use super::super::{App, Focus, Message};
use super::field::field;
use super::{beside_the_scrollbar, ring, stop};

const CARD_WIDTH: f32 = 168.0;
const CARD_LOGO: f32 = 48.0;

impl App {
    pub(super) fn catalog_page(&self, narrow: bool) -> Element<'_, Message> {
        let lang = self.lang;
        let title = row![
            text(lang.pick("Catalog", "Catalogue")).size(28).width(Fill),
            ring(
                button(text(lang.pick("Back", "Retour")).size(14))
                    .on_press(Message::Browse(BrowseMessage::Close))
                    .padding([6, 14])
                    .style(theme::card_button(false)),
                self.has_focus(Focus::CloseCatalog),
            ),
        ]
        .align_y(iced::Center);
        let body = match (&self.catalog, self.opened_system()) {
            (CatalogState::Ready(_), Some(system)) => self.system_page(system, narrow),
            (CatalogState::Ready(systems), None) => self.catalog_grid(systems, narrow),
            (CatalogState::Failed(error), _) => quiet(error.clone()),
            _ => quiet(
                lang.pick(
                    "Reading the list of systems...",
                    "Lecture de la liste des systèmes...",
                )
                .to_owned(),
            ),
        };
        let notice = self.catalog_notice().map(|notice| quiet(notice.to_owned()));
        column![title].extend(notice).push(body).spacing(14).into()
    }

    fn catalog_grid<'a>(&'a self, systems: &'a [System], narrow: bool) -> Element<'a, Message> {
        let lang = self.lang;
        let search = ring(
            field(
                &Focus::CatalogSearch,
                lang.pick(
                    "Search: Ubuntu, Fedora, Windows…",
                    "Rechercher : Ubuntu, Fedora, Windows…",
                ),
                &self.browse.filter.search,
            )
            .on_input(|value| Message::Browse(BrowseMessage::Search(value))),
            self.has_focus(Focus::CatalogSearch),
        );
        let shown = self.browsed();
        let grid: Element<'a, Message> = if shown.is_empty() {
            quiet(
                lang.pick("No system matches.", "Aucun système ne correspond.")
                    .to_owned(),
            )
        } else {
            let cards = shown.into_iter().map(|system| self.system_card(system));
            scrollable(
                Row::with_children(cards)
                    .spacing(12)
                    .padding(beside_the_scrollbar(narrow, 0.0))
                    .wrap()
                    .vertical_spacing(12),
            )
            .id(SCREEN)
            .height(Fill)
            .into()
        };
        column![search, self.catalog_filters(systems), grid]
            .spacing(12)
            .into()
    }

    fn system_card<'a>(&'a self, system: &'a System) -> Element<'a, Message> {
        let count = self.image_count(system);
        let content = column![
            sized_logo(system.icon.as_ref(), CARD_LOGO),
            text(system.name.as_str()).size(15),
            text(count).size(12).color(theme::muted()),
        ]
        .spacing(6);
        let focused = self.has_focus(Focus::System(system.name.clone()));
        let card = button(content)
            .on_press(Message::Browse(BrowseMessage::OpenSystem(
                system.name.clone(),
            )))
            .width(Length::Fixed(CARD_WIDTH))
            .padding(12)
            .style(theme::card(false, focused));
        stop(card, focused).into()
    }
}

fn quiet<'a>(line: String) -> Element<'a, Message> {
    text(line).size(14).color(theme::muted()).into()
}
