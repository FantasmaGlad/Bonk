// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_catalog::search::Support;
use bonk_hal::Lang;

use crate::catalog::System;
use crate::terms::Terms;

use super::{BrowseFilter, BrowseMessage, desktop_label, media_label, options};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKind {
    Uses,
    Base,
    Desktop,
    Media,
    Support,
}

const TARGET: &str = "target";

impl FilterKind {
    pub const ALL: [Self; 4] = [Self::Uses, Self::Base, Self::Desktop, Self::Media];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Uses => "uses",
            Self::Base => "base",
            Self::Desktop => "desktop",
            Self::Media => "media",
            Self::Support => "support",
        }
    }

    #[must_use]
    pub fn message(self, id: Option<String>) -> BrowseMessage {
        match self {
            Self::Uses => BrowseMessage::Uses(id),
            Self::Base => BrowseMessage::Base(id),
            Self::Desktop => BrowseMessage::Desktop(id),
            Self::Media => BrowseMessage::Media(id),
            Self::Support => BrowseMessage::Whole(id.is_none()),
        }
    }

    fn all(self, lang: Lang) -> &'static str {
        match self {
            Self::Uses => lang.pick("All uses", "Tous les usages"),
            Self::Base => lang.pick("All bases", "Toutes les bases"),
            Self::Desktop => lang.pick("All desktops", "Tous les bureaux"),
            Self::Media => lang.pick("All media", "Tous les supports"),
            Self::Support => lang.pick("Whole list", "Toute la liste"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterList {
    pub kind: FilterKind,
    pub all: &'static str,
    pub entries: Vec<(String, String)>,
    pub chosen: Option<String>,
}

impl FilterList {
    #[must_use]
    pub fn label_of(&self, id: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(known, _)| known == id)
            .map(|(_, label)| label.as_str())
    }

    #[must_use]
    pub fn id_of(&self, label: &str) -> Option<String> {
        self.entries
            .iter()
            .find(|(_, known)| known == label)
            .map(|(id, _)| id.clone())
    }
}

#[must_use]
pub fn filter_lists(
    systems: &[System],
    terms: &Terms,
    filter: &BrowseFilter,
    support: Option<Support>,
    lang: Lang,
) -> Vec<FilterList> {
    let mut lists = Vec::from(kind_lists(systems, terms, filter, lang));
    lists.extend(support.map(|support| FilterList {
        kind: FilterKind::Support,
        all: FilterKind::Support.all(lang),
        entries: vec![(TARGET.to_owned(), target_label(support, lang).to_owned())],
        chosen: (!filter.whole).then(|| TARGET.to_owned()),
    }));
    lists
}

fn target_label(support: Support, lang: Lang) -> &'static str {
    match support {
        Support::Drive => lang.pick("For the chosen disk", "Pour le disque choisi"),
        Support::Disc { .. } => lang.pick("For the chosen burner", "Pour le graveur choisi"),
    }
}

fn kind_lists(
    systems: &[System],
    terms: &Terms,
    filter: &BrowseFilter,
    lang: Lang,
) -> [FilterList; 4] {
    let offered = options(systems, terms);
    let (uses, bases) = (terms.uses(), terms.bases());
    FilterKind::ALL.map(|kind| {
        let (ids, chosen) = match kind {
            FilterKind::Uses => (&offered.uses, &filter.uses),
            FilterKind::Base => (&offered.bases, &filter.base),
            FilterKind::Desktop => (&offered.desktops, &filter.desktop),
            FilterKind::Media | FilterKind::Support => (&offered.media, &filter.media),
        };
        let label = |id: &str| match kind {
            FilterKind::Uses => uses.label(id, lang),
            FilterKind::Base => bases.label(id, lang),
            FilterKind::Desktop => desktop_label(id, lang),
            FilterKind::Media | FilterKind::Support => media_label(id, lang),
        };
        FilterList {
            kind,
            all: kind.all(lang),
            entries: ids.iter().map(|id| (id.clone(), label(id))).collect(),
            chosen: chosen.clone(),
        }
    })
}
