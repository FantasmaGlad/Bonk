// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Disk;

use crate::model::{Effects, Model};

impl Model {
    pub(super) fn select_only_disk(&mut self) {
        if !self.auto_select || self.selected.is_some() {
            return;
        }
        let offered: Vec<String> = self
            .entries()
            .iter()
            .filter(|(_, verdict)| verdict.is_writable())
            .map(|(disk, _)| disk.id.clone())
            .collect();
        if let [only] = offered.as_slice()
            && self.auto_selected.as_ref() != Some(only)
        {
            self.auto_selected = Some(only.clone());
            self.selected = Some(only.clone());
        }
    }

    pub(super) fn on_disks_loaded(&mut self, disks: Vec<Disk>) -> Effects {
        log::debug!(target: "bonk::gui", disks = disks.len(); "enumeration result received");
        self.loading = false;
        self.answered = true;
        self.error = None;
        self.disks = disks;
        self.drop_lost_selection();
        self.select_only_disk();
        self.sync_write();
        self.fix_focus();
        self.load_menu()
    }

    pub(super) fn on_detection_failed(&mut self, error: String) -> Effects {
        log::warn!(target: "bonk::gui", reason = error.as_str(); "enumeration failed");
        self.loading = false;
        self.disks.clear();
        self.selected = None;
        self.error = Some(error);
        self.sync_write();
        self.fix_focus();
        Vec::new()
    }
}
