// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::Element;
use iced::widget::Row;

use bonk_ui::browse::FilterList;
use bonk_ui::catalog::System;

use super::super::super::{App, Message};
use super::super::field;

impl App {
    pub(super) fn catalog_filters<'a>(&'a self, systems: &'a [System]) -> Element<'a, Message> {
        let lists = self.filter_lists(systems);
        Row::with_children(lists.into_iter().map(list))
            .spacing(8)
            .wrap()
            .into()
    }
}

fn list<'a>(filter: FilterList) -> Element<'a, Message> {
    let shown = filter
        .chosen
        .as_deref()
        .and_then(|id| filter.label_of(id))
        .unwrap_or(filter.all)
        .to_owned();
    let mut labels: Vec<String> = vec![filter.all.to_owned()];
    labels.extend(filter.entries.iter().map(|(_, label)| label.clone()));
    field::filter(labels, shown, move |picked: String| {
        Message::Browse(filter.kind.message(filter.id_of(&picked)))
    })
    .into()
}
