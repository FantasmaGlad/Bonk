// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::catalog::{CatalogState, MenuKind};
use crate::closing::Closing;
use crate::model::{Focus, Model, WriteState};
use crate::settings::Screen;
use crate::vault::VaultButton;

impl Model {
    #[must_use]
    pub fn focus_order(&self) -> Vec<Focus> {
        if self.closes() {
            return Vec::new();
        }
        if let Some(choices) = self.dialog_choices() {
            return choices.into();
        }
        match self.screen {
            Screen::Main => self.main_focus_order(),
            Screen::Settings => self.settings_focus_order(),
            Screen::Library => self.library_focus_order(),
            Screen::Catalog => self.catalog_focus_order(),
        }
    }

    pub(super) fn dialog_choices(&self) -> Option<[Focus; 2]> {
        if matches!(self.closing, Closing::Asked { .. }) {
            return Some([Focus::KeepGoing, Focus::CancelAndClose]);
        }
        self.internal_to_confirm()
            .map(|_| [Focus::GiveUp, Focus::EraseInternal])
    }

    fn main_focus_order(&self) -> Vec<Focus> {
        let mut order = Vec::new();
        if !self.offline {
            order.extend([Focus::Tor, Focus::Catalog]);
        }
        order.extend([Focus::Library, Focus::Settings]);
        if matches!(
            self.write,
            WriteState::Running { .. } | WriteState::Finished { .. }
        ) {
            order.push(Focus::Action);
        }
        if self.vault.stands() {
            order.extend(self.vault.stops());
        }
        if self.error.is_none() {
            for (disk, _) in self.entries() {
                self.card_focus(&disk.id, false, &mut order);
            }
            for drive in self.drives() {
                self.card_focus(&drive.id, true, &mut order);
            }
        }
        order.push(Focus::Copy);
        order
    }

    fn card_focus(&self, id: &str, drive: bool, order: &mut Vec<Focus>) {
        order.push(Focus::Disk(id.to_owned()));
        if self.selected.as_deref() != Some(id) {
            return;
        }
        order.push(Focus::Details);
        if self.vault.disk_id() == Some(id) && !self.vault.stands() {
            order.extend(self.vault.stops());
        }
        if self.write.disk_id() != Some(id) || !self.draft_shown() {
            return;
        }
        self.image_focus(order);
        if drive {
            self.burn_focus(order);
        } else {
            self.write_focus(order);
        }
        order.push(Focus::Action);
    }

    fn image_focus(&self, order: &mut Vec<Focus>) {
        if !self.offline {
            order.push(Focus::Menu);
        }
        if self.menu_open && matches!(self.catalog, CatalogState::Ready(_)) {
            order.push(Focus::MenuSearch);
            order.extend(MenuKind::ALL.map(Focus::MenuFilter));
        }
        order.push(Focus::Advanced);
        if self.advanced {
            order.extend([Focus::Image, Focus::Browse, Focus::Hash]);
        }
    }

    fn write_focus(&self, order: &mut Vec<Focus>) {
        if self.advanced {
            order.extend([Focus::Raw, Focus::Mbr]);
        }
        order.push(Focus::Vault(VaultButton::Open));
    }

    fn burn_focus(&self, order: &mut Vec<Focus>) {
        order.push(Focus::Erase);
        if self.advanced {
            order.extend([Focus::Test, Focus::Speed, Focus::Copies, Focus::Verify]);
        }
    }

    pub fn fix_focus(&mut self) {
        if self
            .focus
            .as_ref()
            .is_some_and(|focus| !self.focus_order().contains(focus))
        {
            self.focus = None;
        }
    }
}
