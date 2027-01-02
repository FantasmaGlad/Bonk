// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Disk;

use crate::model::{Effects, Model};

pub(crate) type Medium = (
    String,
    u64,
    Vec<(String, Option<String>, Option<String>, u64)>,
);

pub(crate) fn medium(disk: &Disk) -> Medium {
    let partitions = disk.partitions.iter().map(|partition| {
        (
            partition.path.clone(),
            partition.label.clone(),
            partition.fs_type.clone(),
            partition.size_bytes,
        )
    });
    (disk.path.clone(), disk.size_bytes, partitions.collect())
}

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
        let swapped = self.selected_disk_differs(&disks);
        self.disks = disks;
        self.drop_lost_selection();
        self.select_only_disk();
        if swapped {
            self.restart_choice();
        }
        self.sync_write();
        self.fix_focus();
        self.load_menu()
    }

    fn selected_disk_differs(&self, disks: &[Disk]) -> bool {
        let Some(id) = &self.selected else {
            return false;
        };
        let find = |disks: &[Disk]| disks.iter().find(|disk| &disk.id == id).map(medium);
        matches!((find(&self.disks), find(disks)), (Some(before), Some(after)) if before != after)
    }

    pub(crate) fn restart_choice(&mut self) {
        self.confirming_internal = false;
        self.restart_delay();
    }

    pub(super) fn on_detection_failed(&mut self, error: String) -> Effects {
        log::warn!(target: "bonk::gui", reason = error.as_str(); "enumeration failed");
        self.loading = false;
        self.disks.clear();
        self.lose_selection();
        self.error = Some(error);
        self.sync_write();
        self.fix_focus();
        Vec::new()
    }
}
