// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::{VaultAction, VaultMessage, VaultState};
use crate::model::{Focus, Model};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultButton {
    Open,
    Prepare,
    Add,
    Update,
    Close,
    Confirm,
    Back,
    Cancel,
}

impl VaultButton {
    #[must_use]
    pub fn message(self) -> VaultMessage {
        match self {
            Self::Open => VaultMessage::Open,
            Self::Prepare => VaultMessage::Prepare,
            Self::Add => VaultMessage::Browse,
            Self::Update => VaultMessage::Update,
            Self::Close => VaultMessage::Close,
            Self::Confirm => VaultMessage::Confirm,
            Self::Back => VaultMessage::Back,
            Self::Cancel => VaultMessage::Cancel,
        }
    }
}

impl VaultState {
    #[must_use]
    pub fn buttons(&self) -> &'static [VaultButton] {
        match self {
            Self::Closed
            | Self::Busy {
                action: VaultAction::List,
                ..
            } => &[],
            Self::Busy { .. } => &[VaultButton::Cancel],
            Self::NotVault { .. } => &[VaultButton::Prepare, VaultButton::Close],
            Self::Confirming { .. } => &[VaultButton::Confirm, VaultButton::Back],
            Self::Ready { .. } => &[VaultButton::Add, VaultButton::Update, VaultButton::Close],
            Self::Finished { .. } => &[VaultButton::Back],
        }
    }

    pub(crate) fn stops(&self) -> impl Iterator<Item = Focus> {
        self.buttons().iter().copied().map(Focus::Vault)
    }
}

impl Model {
    pub(super) fn focus_follows_the_vault(&mut self) {
        if self.focus.is_none() && self.focus_shown {
            self.focus = self
                .vault
                .stops()
                .last()
                .or(Some(Focus::Vault(VaultButton::Open)));
            self.fix_focus();
        }
    }
}
