// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Disk;

use super::{VaultAction, VaultState, VaultWords};
use crate::hold::Hold;
use crate::model::{Model, WriteState};
use crate::recap;
use crate::update::medium;

impl Model {
    pub(super) fn remember_vault_disk(&mut self, id: &str) {
        if let Some(disk) = self.disks.iter().find(|disk| disk.id == id) {
            self.vault_disk = Some(disk.clone());
        }
    }

    pub(crate) fn follow_selection(&mut self) {
        let shown = |id: &str| {
            self.selected.as_deref() == Some(id) && self.is_target(id) && !self.vault_swapped(id)
        };
        let lost = !self.vault.stands() && self.vault.disk_id().is_some_and(|id| !shown(id));
        if lost {
            self.vault = VaultState::Closed;
            self.vault_pick = None;
        }
    }

    fn vault_swapped(&self, id: &str) -> bool {
        let of = |disk: &&Disk| disk.id == id;
        let read = self.vault_disk.as_ref().filter(of);
        let listed = self.disks.iter().find(of);
        matches!((read, listed), (Some(read), Some(listed)) if medium(read) != medium(listed))
    }

    #[must_use]
    pub fn draft_shown(&self) -> bool {
        matches!(&self.write, WriteState::Draft { disk_id, .. }
            if self.vault.disk_id() != Some(disk_id.as_str()))
    }

    #[must_use]
    pub fn vault_line(&self) -> Option<String> {
        let id = self.vault.disk_id()?;
        let listed = self.disks.iter().find(|disk| disk.id == id);
        let kept = || {
            self.vault_disk
                .as_ref()
                .filter(|disk: &&Disk| disk.id == id)
        };
        Some(recap::target_line(self.lang, listed.or_else(kept)?))
    }

    #[must_use]
    pub fn vault_hold(&self) -> Option<Hold> {
        if self.closes() {
            Some(Hold::Hidden)
        } else if self.vault.is_busy() {
            Some(Hold::Vault)
        } else if matches!(self.write, WriteState::Running { .. }) {
            Some(Hold::Writing)
        } else {
            (self.one_task && self.downloading()).then_some(Hold::Download)
        }
    }

    #[must_use]
    pub fn vault_allows(&self, action: VaultAction) -> bool {
        self.vault_hold().is_none() && !(action.fetches() && self.network_closed())
    }

    #[must_use]
    pub fn vault_note(&self) -> Option<String> {
        let fetches = match &self.vault {
            VaultState::NotVault { .. } | VaultState::Ready { .. } => true,
            VaultState::Confirming { action, .. } => action.fetches(),
            _ => return None,
        };
        let held = self.vault_hold().and_then(|hold| hold.line(self.lang));
        held.or_else(|| self.vault_network_note().filter(|_| fetches))
    }

    fn vault_network_note(&self) -> Option<String> {
        if self.offline {
            Some(VaultWords::new(self.lang).offline.to_owned())
        } else {
            self.network_closed()
                .then(|| self.closed_reason().to_owned())
        }
    }
}
