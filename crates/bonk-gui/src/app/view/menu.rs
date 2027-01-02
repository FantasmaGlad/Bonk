// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::PathBuf;

use bonk_hal::Lang;
use iced::widget::{Column, button, column, container, image, row, scrollable, text};
use iced::{Element, Length, Padding};

use bonk_ui::catalog::*;

use crate::theme;

use super::super::reveal::MARKED;
use super::super::{App, Focus, Message};
use super::field::{field, filter};
use super::ring;

const MENU: &str = "menu-images";

fn logo(icon: Option<&PathBuf>) -> Element<'_, Message> {
    sized_logo(icon, 24.0)
}

pub(crate) fn sized_logo(icon: Option<&PathBuf>, side: f32) -> Element<'_, Message> {
    match icon {
        Some(path) => image(image::Handle::from_path(path))
            .width(Length::Fixed(side))
            .height(Length::Fixed(side))
            .into(),
        None => container(text(""))
            .width(Length::Fixed(side))
            .height(Length::Fixed(side))
            .into(),
    }
}

pub(crate) fn menu_button<'a>(
    state: &'a CatalogState,
    image_url: &str,
    open: bool,
    lang: Lang,
) -> Element<'a, Message> {
    let chosen = match state {
        CatalogState::Ready(systems) => find_url(systems, image_url),
        _ => None,
    };
    let content: Element<'a, Message> = match (state, chosen) {
        (_, Some((system, choice))) => row![
            logo(system.icon.as_ref()),
            text(format!("{} {}", choice.name, choice.title(lang))).size(14),
        ]
        .spacing(8)
        .align_y(iced::Center)
        .into(),
        (CatalogState::Loading | CatalogState::NotLoaded, _) => text(lang.pick(
            "Reading the list of systems...",
            "Lecture de la liste des systèmes...",
        ))
        .size(14)
        .into(),
        (CatalogState::Failed(_), _) => text(lang.pick(
            "List of systems unavailable",
            "Liste des systèmes indisponible",
        ))
        .size(14)
        .into(),
        (CatalogState::Ready(_), None) => {
            text(lang.pick("Choose a system...", "Choisir un système..."))
                .size(14)
                .into()
        }
    };
    let arrow = text(if open { "^" } else { "v" }).size(14);
    button(
        row![content, iced::widget::space::horizontal(), arrow]
            .spacing(8)
            .align_y(iced::Center),
    )
    .on_press_maybe(matches!(state, CatalogState::Ready(_)).then_some(Message::ToggleMenu))
    .width(Length::Fill)
    .padding([8, 12])
    .style(theme::card_button(false))
    .into()
}

fn menu_row<'a>(
    system: &'a System,
    choice: &'a Choice,
    highlighted: bool,
    note: Option<String>,
    lang: Lang,
) -> Element<'a, Message> {
    let title = format!("{} {}", choice.name, choice.title(lang));
    let line = row![logo(system.icon.as_ref()), text(title).size(14)]
        .spacing(8)
        .align_y(iced::Center);
    let line = match &choice.note {
        Some(note) => Element::from(column![
            line,
            text(note.as_str()).size(12).color(theme::muted())
        ]),
        None => line.into(),
    };
    match note {
        None => {
            let line = button(line)
                .on_press(Message::MenuChose(Box::new(choice.clone())))
                .width(Length::Fill)
                .padding([4, 8])
                .style(theme::card_button(highlighted));
            let line = container(line);
            if highlighted { line.id(MARKED) } else { line }.into()
        }
        Some(note) => {
            let note = text(note).size(12).color(theme::muted());
            container(column![line, note]).padding([4, 8]).into()
        }
    }
}

fn no_match<'a>(lang: Lang) -> Element<'a, Message> {
    text(lang.pick(
        "No image matches this search and these filters.",
        "Aucune image ne correspond à cette recherche et à ces filtres.",
    ))
    .size(14)
    .into()
}

impl App {
    pub(super) fn menu_list<'a>(&'a self, systems: &'a [System]) -> Element<'a, Message> {
        let (lang, highlighted) = (self.lang, self.menu_index);
        let rows = self.menu_rows(systems);
        let marked = rows
            .iter()
            .find(|(_, _, index)| *index == Some(highlighted))
            .map(|(_, choice, _)| *choice);
        let search = self.menu_search(marked);
        let nothing = rows.is_empty().then(|| no_match(lang));
        let lines = Column::with_children(rows.into_iter().map(|(system, choice, index)| {
            let note = index.is_none().then(|| self.choice_note(choice)).flatten();
            menu_row(system, choice, index == Some(highlighted), note, lang)
        }))
        .push(nothing)
        .spacing(2);
        column![
            search,
            self.menu_filters(systems),
            scrollable(lines.padding(Padding::ZERO.right(16)))
                .id(MENU)
                .height(Length::Fixed(260.0)),
        ]
        .spacing(6)
        .into()
    }

    fn menu_search<'a>(&'a self, highlighted: Option<&Choice>) -> Element<'a, Message> {
        let choose = highlighted.map(|choice| Message::MenuChose(Box::new(choice.clone())));
        let hint = self.lang.pick(
            "Search by name: Ubuntu, Kubuntu, Windows…",
            "Rechercher par nom : Ubuntu, Kubuntu, Windows…",
        );
        let input = field(&Focus::MenuSearch, hint, &self.menu_filter.search)
            .on_input(Message::MenuSearch)
            .on_submit(choose.unwrap_or(Message::FieldSubmitted))
            .padding(6)
            .size(13);
        ring(input, self.has_focus(Focus::MenuSearch))
    }

    fn menu_filters<'a>(&'a self, systems: &[System]) -> Element<'a, Message> {
        let filters = self.menu_lists(systems).map(|list| {
            let focused = self.has_focus(Focus::MenuFilter(list.kind));
            filter(list, focused, MenuKind::message)
        });
        row(filters).spacing(8).wrap().vertical_spacing(8).into()
    }
}
