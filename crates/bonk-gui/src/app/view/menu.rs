// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::PathBuf;

use bonk_hal::Lang;
use iced::widget::{Column, button, column, container, image, row, scrollable, text};
use iced::{Element, Length};

use bonk_ui::catalog::*;
use bonk_ui::terms::Terms;

use crate::app::Model;
use crate::theme;

use super::super::Message;
use super::field;

pub(crate) const MENU: &str = "menu-images";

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

fn with_all(mut values: Vec<String>, all: &str) -> Vec<String> {
    values.insert(0, all.to_owned());
    values
}

fn arch_filter<'a>(arches: Vec<String>, chosen: Option<&str>, lang: Lang) -> Element<'a, Message> {
    let all = all_arches(lang);
    let names = with_all(arches.iter().map(|a| arch_label(a, lang)).collect(), all);
    let shown = chosen.map_or_else(|| all.to_owned(), |a| arch_label(a, lang));
    field::filter(names, shown, move |value: String| {
        Message::MenuArch(
            arches
                .iter()
                .find(|id| arch_label(id, lang) == value)
                .cloned(),
        )
    })
    .into()
}

fn menu_filters<'a>(
    systems: &[System],
    filter: &MenuFilter,
    terms: &Terms,
    lang: Lang,
) -> Element<'a, Message> {
    let (all_cat, all_base, all_sys) = (all_categories(lang), all_bases(lang), all_systems(lang));
    let lists = filter.lists(systems, terms);
    let (uses, bases) = (terms.uses(), terms.bases());
    let labels = |ids: &[String], list: bonk_ui::terms::List<'_>, all: &str| {
        with_all(ids.iter().map(|id| list.label(id, lang)).collect(), all)
    };
    let shown = |id: Option<&str>, list: bonk_ui::terms::List<'_>, all: &str| {
        id.map_or_else(|| all.to_owned(), |id| list.label(id, lang))
    };
    let categories = labels(&lists.categories, uses, all_cat);
    let base_names = labels(&lists.bases, bases, all_base);
    let category = shown(filter.category.as_deref(), uses, all_cat);
    let base = shown(filter.base.as_deref(), bases, all_base);
    let names = with_all(lists.systems, all_sys);
    let system = filter.system.clone().unwrap_or_else(|| all_sys.to_owned());
    let (for_uses, for_bases) = (terms.clone(), terms.clone());
    row![
        field::filter(categories, category, move |value: String| {
            Message::MenuCategory(for_uses.uses().id_of(&value, lang))
        }),
        field::filter(base_names, base, move |value: String| {
            Message::MenuBase(for_bases.bases().id_of(&value, lang))
        }),
        field::filter(names, system, move |value: String| {
            Message::MenuSystem((value != all_sys).then_some(value))
        }),
        arch_filter(lists.arches, filter.arch.as_deref(), lang),
    ]
    .spacing(8)
    .wrap()
    .vertical_spacing(8)
    .into()
}

fn menu_search<'a>(
    filter: &MenuFilter,
    highlighted: Option<&Choice>,
    lang: Lang,
) -> Element<'a, Message> {
    let choose = highlighted.map(|choice| Message::MenuChose(Box::new(choice.clone())));
    field::field(
        lang.pick(
            "Search by name: Ubuntu, Kubuntu, Windows…",
            "Rechercher par nom : Ubuntu, Kubuntu, Windows…",
        ),
        &filter.search,
    )
    .on_input(Message::MenuSearch)
    .on_submit(choose.unwrap_or(Message::FieldSubmitted))
    .padding(6)
    .size(13)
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
        None => button(line)
            .on_press(Message::MenuChose(Box::new(choice.clone())))
            .width(Length::Fill)
            .padding([4, 8])
            .style(theme::card_button(highlighted))
            .into(),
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

pub(crate) fn menu_list<'a>(
    model: &'a Model,
    systems: &'a [System],
    highlighted: usize,
) -> Element<'a, Message> {
    let (filter, lang) = (&model.menu_filter, model.lang);
    let rows = model.menu_rows(systems);
    let marked = rows
        .iter()
        .find(|(_, _, index)| *index == Some(highlighted))
        .map(|(_, choice, _)| *choice);
    let search = menu_search(filter, marked, lang);
    let nothing = rows.is_empty().then(|| no_match(lang));
    let lines = Column::with_children(rows.into_iter().map(|(system, choice, index)| {
        let note = index.is_none().then(|| model.choice_note(choice)).flatten();
        menu_row(system, choice, index == Some(highlighted), note, lang)
    }))
    .push(nothing)
    .spacing(2);
    column![
        search,
        menu_filters(systems, filter, &model.terms, lang),
        scrollable(lines.padding(iced::Padding::ZERO.right(16)))
            .id(MENU)
            .height(Length::Fixed(260.0)),
    ]
    .spacing(6)
    .into()
}
