// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod anyway;
mod download;
mod filter;
mod labels;
mod lists;
mod text;

pub use crate::filter_list::FilterList;
pub use anyway::anyway_button;
pub use download::{DownloadState, Step, download_args};
pub use filter::{BrowseFilter, Options, options};
pub use labels::{desktop_label, media_label};
pub use lists::{FilterKind, filter_lists};
pub use text::{variant_facts, writable_count};

use crate::catalog::{CatalogState, Choice, System};
use crate::model::{Effects, Focus, Model};
use crate::settings::Screen;

#[derive(Debug, Default)]
pub struct BrowseState {
    pub filter: BrowseFilter,
    pub opened: Option<String>,
    pub download: Option<DownloadState>,
    pub anyway: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BrowseMessage {
    Open,
    Close,
    Search(String),
    Uses(Option<String>),
    Base(Option<String>),
    Desktop(Option<String>),
    Media(Option<String>),
    Whole(bool),
    OpenSystem(String),
    CloseSystem,
    Write(String),
    WriteAnyway(String),
    Download(String),
    CancelDownload,
    DownloadEvent(crate::event::Event),
    DismissDownload,
}

impl Model {
    #[must_use]
    pub fn opened_system(&self) -> Option<&System> {
        let CatalogState::Ready(systems) = &self.catalog else {
            return None;
        };
        let name = self.browse.opened.as_ref()?;
        systems.iter().find(|system| &system.name == name)
    }

    #[must_use]
    pub fn browsed(&self) -> Vec<&System> {
        match &self.catalog {
            CatalogState::Ready(systems) => self.browse.filter.apply(systems, self.support()),
            _ => Vec::new(),
        }
    }

    #[must_use]
    pub fn keeps_choice(&self, system: &System, choice: &Choice) -> bool {
        self.browse
            .filter
            .keeps_choice(system, choice, self.support())
    }

    #[must_use]
    pub fn filter_lists(&self, systems: &[System]) -> Vec<FilterList<FilterKind>> {
        filter_lists(
            systems,
            &self.terms,
            &self.browse.filter,
            self.support(),
            self.lang,
        )
    }

    #[must_use]
    pub fn image_count(&self, system: &System) -> String {
        writable_count(system, self.support(), self.lang)
    }

    pub fn apply_browse(&mut self, message: BrowseMessage) -> Effects {
        if let Some(focus) = focus_of(&message) {
            self.focus = Some(focus);
        }
        let filter = &mut self.browse.filter;
        match message {
            BrowseMessage::Open => return self.open_browse(),
            BrowseMessage::Close => {
                self.screen = Screen::Main;
                self.focus = Some(Focus::Catalog);
            }
            BrowseMessage::Search(text) => filter.search = text,
            BrowseMessage::Uses(id) => filter.uses = id,
            BrowseMessage::Base(id) => filter.base = id,
            BrowseMessage::Desktop(id) => filter.desktop = id,
            BrowseMessage::Media(id) => filter.media = id,
            BrowseMessage::Whole(on) => filter.whole = on,
            BrowseMessage::OpenSystem(name) => {
                self.browse.opened = Some(name);
                self.focus = Some(Focus::CloseSystem);
            }
            BrowseMessage::CloseSystem => {
                self.focus = self.browse.opened.take().map(Focus::System);
            }
            BrowseMessage::Write(id) => return self.write_from_catalog(id, false),
            BrowseMessage::WriteAnyway(id) => return self.write_from_catalog(id, true),
            BrowseMessage::Download(id) => return self.start_download(id),
            BrowseMessage::CancelDownload => return self.stop(crate::stop::Job::Download),
            BrowseMessage::DownloadEvent(event) => return self.download_event(event),
            BrowseMessage::DismissDownload => {
                if !self
                    .browse
                    .download
                    .as_ref()
                    .is_some_and(DownloadState::running)
                {
                    self.browse.download = None;
                }
            }
        }
        Vec::new()
    }

    fn open_browse(&mut self) -> Effects {
        if self.offline {
            return Vec::new();
        }
        self.screen = Screen::Catalog;
        self.focus = Some(Focus::CloseCatalog);
        if matches!(
            self.catalog,
            CatalogState::NotLoaded | CatalogState::Failed(_)
        ) {
            return self.read_catalog();
        }
        Vec::new()
    }

    fn write_from_catalog(&mut self, id: String, anyway: bool) -> Effects {
        let support = self.support();
        let writable = self.opened_system().is_some_and(|system| {
            system.choices.iter().any(|choice| {
                choice.id == id
                    && if anyway {
                        choice.goes_anyway(support)
                    } else {
                        choice.goes_to(support)
                    }
            })
        });
        if !writable {
            return Vec::new();
        }
        self.browse.anyway = anyway.then(|| id.clone());
        self.screen = Screen::Main;
        self.browse.opened = None;
        self.focus = None;
        self.request_image(id)
    }

    #[must_use]
    pub fn catalog_focus_order(&self) -> Vec<Focus> {
        let mut order = vec![Focus::CloseCatalog];
        match self.opened_system() {
            Some(system) => {
                order.push(Focus::CloseSystem);
                if self.shows_download(system) {
                    order.push(Focus::DownloadAction);
                }
                order.extend(
                    system
                        .choices
                        .iter()
                        .filter(|choice| self.keeps_choice(system, choice))
                        .flat_map(|choice| self.variant_focus(choice)),
                );
            }
            None => {
                if let CatalogState::Ready(systems) = &self.catalog {
                    order.push(Focus::CatalogSearch);
                    let lists = self.filter_lists(systems).into_iter();
                    order.extend(lists.map(|list| Focus::CatalogFilter(list.kind)));
                }
                order.extend(
                    self.browsed()
                        .iter()
                        .map(|system| Focus::System(system.name.clone())),
                );
            }
        }
        order
    }

    fn shows_download(&self, system: &System) -> bool {
        let id = self.browse.download.as_ref().map(DownloadState::id);
        system
            .choices
            .iter()
            .any(|choice| Some(choice.id.as_str()) == id)
    }

    fn variant_focus(&self, choice: &Choice) -> Vec<Focus> {
        let id = || choice.id.clone();
        if choice.goes_to(self.support()) {
            vec![Focus::Variant(id()), Focus::Download(id())]
        } else if self.offers_anyway(choice) {
            vec![Focus::Download(id()), Focus::Anyway(id())]
        } else if choice.downloads() {
            vec![Focus::Download(id())]
        } else {
            Vec::new()
        }
    }
}

fn focus_of(message: &BrowseMessage) -> Option<Focus> {
    let filter = match message {
        BrowseMessage::Search(_) => return Some(Focus::CatalogSearch),
        BrowseMessage::Uses(_) => FilterKind::Uses,
        BrowseMessage::Base(_) => FilterKind::Base,
        BrowseMessage::Desktop(_) => FilterKind::Desktop,
        BrowseMessage::Media(_) => FilterKind::Media,
        BrowseMessage::Whole(_) => FilterKind::Support,
        _ => return None,
    };
    Some(Focus::CatalogFilter(filter))
}

#[cfg(test)]
pub(crate) mod tests;
