// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::mem::{Discriminant, discriminant};
use std::time::{Duration, Instant};

use crate::closing::Closing;
use crate::model::{Model, WRITE_DELAY, WriteState};
use crate::settings::Screen;
use crate::text;
use crate::vault::VaultState;

pub const COPIED: Duration = Duration::from_secs(2);

#[derive(PartialEq, Eq)]
pub(crate) struct Layout {
    screen: Screen,
    draft: bool,
    vault: Discriminant<VaultState>,
    details: bool,
    menu: bool,
    closing: bool,
    disks: Vec<(String, usize)>,
    drives: Vec<String>,
    undetected: bool,
}

impl Model {
    pub(crate) fn layout(&self) -> Layout {
        Layout {
            screen: self.screen,
            draft: self.draft_shown(),
            vault: discriminant(&self.vault),
            details: self.details,
            menu: self.menu_open,
            closing: !matches!(self.closing, Closing::No),
            disks: self
                .entries()
                .into_iter()
                .map(|(disk, _)| (disk.id.clone(), disk.partitions.len()))
                .collect(),
            drives: self.drives().iter().map(|drive| drive.id.clone()).collect(),
            undetected: self.error.is_some(),
        }
    }

    pub(crate) fn restart_delay(&mut self) {
        let now = Instant::now();
        if let WriteState::Draft { chosen, .. } = &mut self.write {
            *chosen = now;
        }
        if let VaultState::Confirming { asked, .. } = &mut self.vault {
            *asked = now;
        }
    }

    #[must_use]
    pub fn counts_down(&self) -> bool {
        matches!(self.write, WriteState::Draft { .. })
            || matches!(self.vault, VaultState::Confirming { .. })
            || self.just_removed()
            || self.just_copied()
    }

    fn just_copied(&self) -> bool {
        self.copied.is_some_and(|copied| copied.elapsed() < COPIED)
    }

    #[must_use]
    pub fn copy_button(&self) -> &'static str {
        if self.just_copied() {
            self.lang.pick("Copied", "Copié")
        } else {
            self.lang.pick("Copy", "Copier")
        }
    }

    pub(crate) fn just_removed(&self) -> bool {
        self.library
            .removed
            .is_some_and(|removed| removed.elapsed() < WRITE_DELAY)
    }

    #[must_use]
    pub fn internal_button(&self) -> String {
        let elapsed = match &self.write {
            WriteState::Draft { chosen, .. } => chosen.elapsed(),
            _ => Duration::ZERO,
        };
        let label = self
            .lang
            .pick("Erase this internal disk", "Effacer ce disque interne");
        text::after_delay(self.lang, label, elapsed)
    }
}

#[cfg(test)]
mod tests;
