// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::catalog;
use crate::catalog::{CatalogState, ChoiceSource, MenuKind};
use crate::model::{Effects, Focus, Message, Model, WriteState};
use crate::source::ImageSource;

impl Model {
    pub(super) fn apply_menu(&mut self, message: Message) -> Effects {
        if let Some(focus) = focus_of(&message) {
            self.focus = Some(focus);
        }
        match message {
            Message::RequestImage(id) => return self.request_image(id),
            Message::CatalogLoaded(result) => return self.on_catalog_loaded(result),
            Message::CatalogStopped => return self.on_catalog_stopped(),
            Message::MenuChose(choice) => return self.on_menu_chosen(*choice),
            Message::ToggleMenu => {
                self.focus = Some(Focus::Menu);
                self.menu_open = !self.menu_open;
            }
            Message::MenuCategory(category) => {
                self.menu_filter.category = category;
                self.menu_filter.system = None;
                self.menu_index = 0;
            }
            Message::MenuBase(base) => {
                self.menu_filter.base = base;
                self.menu_filter.system = None;
                self.menu_index = 0;
            }
            Message::MenuSystem(system) => {
                self.menu_filter.system = system;
                self.menu_index = 0;
            }
            Message::MenuSearch(text) => {
                self.menu_filter.search = text;
                self.menu_index = 0;
            }
            Message::MenuArch(arch) => {
                self.menu_filter.arch = arch;
                self.menu_index = 0;
            }
            _ => {}
        }
        Vec::new()
    }

    pub(super) fn on_catalog_loaded(&mut self, result: Result<catalog::Shelf, String>) -> Effects {
        if self.offline {
            return Vec::new();
        }
        if result.is_err() && self.network_closed() {
            return self.read_catalog();
        }
        self.catalog = match result {
            Ok(shelf) => {
                self.catalog_retry.succeeded();
                self.terms = shelf.terms;
                self.catalog_saved = shelf.saved_copy;
                CatalogState::Ready(shelf.systems)
            }
            Err(error) => {
                log::warn!(target: "bonk::gui", reason = error.as_str(); "catalog unavailable");
                self.advanced |= self.catalog_retry.failed();
                CatalogState::Failed(error)
            }
        };
        self.fill_requested();
        Vec::new()
    }

    fn on_catalog_stopped(&mut self) -> Effects {
        if self.offline || !self.network_closed() {
            return Vec::new();
        }
        self.read_catalog()
    }

    pub fn request_image(&mut self, id: String) -> Effects {
        if self.offline {
            log::info!(target: "bonk::gui", image = id.as_str(); "link ignored: offline mode");
            return Vec::new();
        }
        self.requested = Some(id);
        if matches!(self.catalog, CatalogState::Ready(_)) {
            self.fill_requested();
            return Vec::new();
        }
        if matches!(self.catalog, CatalogState::Loading) {
            return Vec::new();
        }
        self.read_catalog()
    }

    pub(super) fn fill_requested(&mut self) {
        let Some((_, crate::model::Requested::Ready(choice))) = self.requested() else {
            return;
        };
        let ChoiceSource::Download { url, sha256, .. } = choice.source.clone() else {
            return;
        };
        if matches!(&self.write, WriteState::Draft { image, .. } if image.is_empty()) {
            self.fill_draft(&ImageSource::Catalog { url, sha256 });
        }
    }

    pub(super) fn on_menu_chosen(&mut self, choice: catalog::Choice) -> Effects {
        let fits = choice.goes_to(self.support());
        if let (WriteState::Draft { .. }, ChoiceSource::Download { url, sha256, .. }, true) =
            (&self.write, choice.source, fits)
        {
            self.fill_draft(&ImageSource::Catalog { url, sha256 });
            self.requested = None;
            self.menu_open = false;
            self.focus = Some(Focus::Action);
        }
        Vec::new()
    }

    pub(crate) fn load_menu(&mut self) -> Effects {
        let needed = matches!(
            self.catalog,
            CatalogState::NotLoaded | CatalogState::Failed(_)
        );
        let waits = !self.catalog_retry.is_due();
        if self.offline || !needed || waits || !matches!(self.write, WriteState::Draft { .. }) {
            return Vec::new();
        }
        self.read_catalog()
    }
}

fn focus_of(message: &Message) -> Option<Focus> {
    let filter = match message {
        Message::MenuSearch(_) => return Some(Focus::MenuSearch),
        Message::MenuCategory(_) => MenuKind::Category,
        Message::MenuBase(_) => MenuKind::Base,
        Message::MenuSystem(_) => MenuKind::System,
        Message::MenuArch(_) => MenuKind::Arch,
        _ => return None,
    };
    Some(Focus::MenuFilter(filter))
}
