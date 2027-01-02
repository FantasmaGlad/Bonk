// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::Element;
use iced::widget::Row;

use bonk_ui::catalog::System;

use super::super::super::{App, Focus, Message};
use super::super::field;

impl App {
    pub(super) fn catalog_filters<'a>(&'a self, systems: &'a [System]) -> Element<'a, Message> {
        let lists = self.filter_lists(systems);
        let filters = lists.into_iter().map(|list| {
            let focused = self.has_focus(Focus::CatalogFilter(list.kind));
            field::filter(list, focused, |kind, id| Message::Browse(kind.message(id)))
        });
        Row::with_children(filters).spacing(8).wrap().into()
    }
}
