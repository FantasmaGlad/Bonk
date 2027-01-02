// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::{all_arches, all_bases, all_categories, all_systems, arch_label};
use crate::catalog::System;
use crate::filter_list::FilterList;
use crate::model::{Message, Model};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Category,
    Base,
    System,
    Arch,
}

impl MenuKind {
    pub const ALL: [Self; 4] = [Self::Category, Self::Base, Self::System, Self::Arch];

    #[must_use]
    pub fn message(self, id: Option<String>) -> Message {
        match self {
            Self::Category => Message::MenuCategory(id),
            Self::Base => Message::MenuBase(id),
            Self::System => Message::MenuSystem(id),
            Self::Arch => Message::MenuArch(id),
        }
    }
}

fn labelled(ids: Vec<String>, label: impl Fn(&str) -> String) -> Vec<(String, String)> {
    ids.into_iter()
        .map(|id| {
            let label = label(&id);
            (id, label)
        })
        .collect()
}

impl Model {
    #[must_use]
    pub fn menu_lists(&self, systems: &[System]) -> [FilterList<MenuKind>; 4] {
        let (filter, lang) = (&self.menu_filter, self.lang);
        let (uses, bases) = (self.terms.uses(), self.terms.bases());
        let lists = filter.lists(systems, &self.terms);
        let list = |kind, all, entries, chosen: &Option<String>| FilterList {
            kind,
            all,
            entries,
            chosen: chosen.clone(),
        };
        [
            list(
                MenuKind::Category,
                all_categories(lang),
                labelled(lists.categories, |id| uses.label(id, lang)),
                &filter.category,
            ),
            list(
                MenuKind::Base,
                all_bases(lang),
                labelled(lists.bases, |id| bases.label(id, lang)),
                &filter.base,
            ),
            list(
                MenuKind::System,
                all_systems(lang),
                labelled(lists.systems, str::to_owned),
                &filter.system,
            ),
            list(
                MenuKind::Arch,
                all_arches(lang),
                labelled(lists.arches, |arch| arch_label(arch, lang)),
                &filter.arch,
            ),
        ]
    }
}
