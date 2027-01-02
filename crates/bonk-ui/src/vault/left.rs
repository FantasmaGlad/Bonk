// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;
use bonk_hal::Lang;

use super::{VaultAction, VaultState};
use crate::event::Outcome;
use crate::model::Model;
use crate::report::Report;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left {
    Unchanged,
    ToPrepare,
    ToAdd,
    Unchecked,
    ToUpdate,
}

impl Left {
    pub(super) fn by(
        action: VaultAction,
        process: Option<u32>,
        phase: Option<Phase>,
        outcome: &Outcome,
    ) -> Option<Self> {
        let silent = outcome.killed() || matches!(outcome, Outcome::Failed { code: None, .. });
        if !silent {
            return None;
        }
        let untouched = process.is_none() || phase == Some(Phase::Download);
        match action {
            VaultAction::List => None,
            _ if untouched => Some(Self::Unchanged),
            VaultAction::Prepare => Some(Self::ToPrepare),
            VaultAction::Update => Some(Self::ToUpdate),
            VaultAction::Add if phase == Some(Phase::Verify) => Some(Self::Unchecked),
            VaultAction::Add => Some(Self::ToAdd),
        }
    }

    pub(crate) fn line(self, lang: Lang) -> &'static str {
        match self {
            Self::Unchanged => lang.pick(
                "The drive was not changed.",
                "Le disque n'a pas été modifié.",
            ),
            Self::ToPrepare => lang.pick(
                "The vault is incomplete and will not start. Prepare it again before using it.",
                "Le coffre est incomplet et ne démarrera pas. Préparez-le de nouveau avant de l'utiliser.",
            ),
            Self::ToAdd => lang.pick(
                "The image was not added in full: add it again. The images already on the vault stay.",
                "L'image n'a pas été ajoutée en entier : ajoutez-la de nouveau. Les images déjà sur le coffre restent.",
            ),
            Self::Unchecked => lang.pick(
                "The image is on the vault but was not checked.",
                "L'image est sur le coffre, mais n'a pas été contrôlée.",
            ),
            Self::ToUpdate => lang.pick(
                "GRUB may be incomplete: update it again before starting from this vault.",
                "GRUB est peut-être incomplet : mettez-le à jour de nouveau avant de démarrer sur ce coffre.",
            ),
        }
    }
}

impl Model {
    #[must_use]
    pub fn vault_report(&self) -> Option<Report> {
        let VaultState::Finished { outcome, .. } = &self.vault else {
            return None;
        };
        Some(match self.vault_left {
            Some(left) => Report::of_vault_left(self.lang, outcome, left),
            None => Report::of_vault(self.lang, outcome),
        })
    }
}
