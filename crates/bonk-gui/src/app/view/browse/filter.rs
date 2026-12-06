use iced::Element;
use iced::widget::{Row, pick_list};

use bonk_ui::browse::{FilterList, filter_lists};
use bonk_ui::catalog::System;

use super::super::super::{App, Message};

impl App {
    pub(super) fn catalog_filters<'a>(&'a self, systems: &'a [System]) -> Element<'a, Message> {
        let lists = filter_lists(systems, &self.terms, &self.browse.filter, self.lang);
        Row::with_children(lists.into_iter().map(list))
            .spacing(8)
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
    pick_list(labels, Some(shown), move |picked: String| {
        Message::Browse(filter.kind.message(filter.id_of(&picked)))
    })
    .text_size(13)
    .into()
}
