// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::model::Nav;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterList<K> {
    pub kind: K,
    pub all: &'static str,
    pub entries: Vec<(String, String)>,
    pub chosen: Option<String>,
}

impl<K> FilterList<K> {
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

    #[must_use]
    pub fn labels(&self) -> Vec<String> {
        let entries = self.entries.iter().map(|(_, label)| label.clone());
        std::iter::once(self.all.to_owned())
            .chain(entries)
            .collect()
    }

    #[must_use]
    pub fn shown(&self) -> &str {
        match &self.chosen {
            Some(id) => self.label_of(id).unwrap_or(id),
            None => self.all,
        }
    }

    pub(crate) fn step(&self, nav: Nav) -> Option<Option<String>> {
        let chosen = self.chosen.as_deref();
        let at = self
            .entries
            .iter()
            .position(|(id, _)| Some(id.as_str()) == chosen);
        let at = at.map_or(0, |at| at + 1);
        let next = match nav {
            Nav::Up => at.checked_sub(1)?,
            Nav::Down if at < self.entries.len() => at + 1,
            _ => return None,
        };
        let entry = next
            .checked_sub(1)
            .map(|entry| self.entries[entry].0.clone());
        Some(entry)
    }
}
