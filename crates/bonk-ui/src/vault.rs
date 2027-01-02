// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::PathBuf;

use bonk_core::write::Phase;

use crate::command::tor_args;
use crate::event::{Event, Outcome, VaultDone};
use crate::model::{Effect, Effects, Model};
use crate::stop::Job;

mod confirm;
mod left;
mod target;
mod words;

pub use confirm::VaultConfirmation;
pub use left::Left;
pub use words::VaultWords;

const NOT_A_VAULT: &str = "E7003";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultAction {
    List,
    Prepare,
    Add,
    Update,
}

impl VaultAction {
    fn name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Prepare => "init",
            Self::Add => "add",
            Self::Update => "update",
        }
    }

    fn fetches(self) -> bool {
        matches!(self, Self::Prepare | Self::Update)
    }
}

#[derive(Debug, Default)]
pub enum VaultState {
    #[default]
    Closed,
    Busy {
        disk_id: String,
        action: VaultAction,
        pid: Option<u32>,
        phase: Option<Phase>,
        done: u64,
        total: Option<u64>,
        rate: f64,
    },
    NotVault {
        disk_id: String,
    },
    Confirming {
        disk_id: String,
        action: VaultAction,
        iso: Option<String>,
    },
    Ready {
        disk_id: String,
        images: Vec<(String, u64)>,
    },
    Finished {
        disk_id: String,
        outcome: Outcome,
    },
}

impl VaultState {
    #[must_use]
    pub fn disk_id(&self) -> Option<&str> {
        match self {
            Self::Closed => None,
            Self::Busy { disk_id, .. }
            | Self::NotVault { disk_id }
            | Self::Confirming { disk_id, .. }
            | Self::Ready { disk_id, .. }
            | Self::Finished { disk_id, .. } => Some(disk_id),
        }
    }

    #[must_use]
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Busy { .. })
    }

    #[must_use]
    pub fn stands(&self) -> bool {
        matches!(self, Self::Busy { .. } | Self::Finished { .. })
    }

    #[must_use]
    pub fn leaves(&self) -> bool {
        matches!(self, Self::Busy { action, phase: None | Some(Phase::Download), .. } if action.fetches())
    }
}

#[derive(Debug, Clone)]
pub enum VaultMessage {
    Open,
    Back,
    Close,
    Prepare,
    Confirm,
    Browse,
    Picked(Option<PathBuf>),
    Update,
    Cancel,
    Event(Event),
}

#[must_use]
pub fn vault_args(
    action: VaultAction,
    disk_id: &str,
    extra: Option<&str>,
    internal: bool,
    show_internal: bool,
    allow_virtual: bool,
) -> Vec<String> {
    let mut args = vec![
        "vault".to_owned(),
        action.name().to_owned(),
        disk_id.to_owned(),
    ];
    args.extend(extra.map(str::to_owned));
    if action != VaultAction::List {
        args.push("--yes".to_owned());
        if internal {
            args.push("--force".to_owned());
        }
    }
    args.extend(["--progress", "json"].map(str::to_owned));
    if show_internal {
        args.push("--show-internal".to_owned());
    }
    if allow_virtual {
        args.push("--allow-virtual".to_owned());
    }
    args
}

impl Model {
    pub(crate) fn run_vault(
        &mut self,
        disk_id: String,
        action: VaultAction,
        extra: Option<&str>,
    ) -> Effects {
        if action.fetches() && self.network_closed() {
            return Vec::new();
        }
        let mut args = vault_args(
            action,
            &disk_id,
            extra,
            self.is_internal(&disk_id),
            self.show_internal,
            self.allow_virtual,
        );
        args.extend(tor_args(self.proxy()));
        log::info!(target: "bonk::gui", action = action.name(); "vault command");
        self.remember_vault_disk(&disk_id);
        if action != VaultAction::List {
            self.last_job = Some(Job::Vault);
        }
        self.vault = VaultState::Busy {
            disk_id,
            action,
            pid: None,
            phase: None,
            done: 0,
            total: None,
            rate: 0.0,
        };
        vec![Effect::RunVault(args)]
    }

    pub fn apply_vault(&mut self, message: VaultMessage) -> Effects {
        let effects = self.vault_step(message);
        self.fix_focus();
        effects
    }

    fn vault_step(&mut self, message: VaultMessage) -> Effects {
        match message {
            VaultMessage::Open => match self.selected.clone() {
                Some(disk_id) if self.vault_hold().is_none() => {
                    self.run_vault(disk_id, VaultAction::List, None)
                }
                _ => Vec::new(),
            },
            VaultMessage::Back => self.back_to_the_vault(),
            VaultMessage::Close if !self.vault.is_busy() => {
                self.vault = VaultState::Closed;
                Vec::new()
            }
            VaultMessage::Prepare if self.vault_allows(VaultAction::Prepare) => {
                if let VaultState::NotVault { disk_id } | VaultState::Ready { disk_id, .. } =
                    &self.vault
                {
                    self.vault = VaultState::Confirming {
                        disk_id: disk_id.clone(),
                        action: VaultAction::Prepare,
                        iso: None,
                    };
                }
                Vec::new()
            }
            VaultMessage::Confirm => self.confirmed_vault(),
            VaultMessage::Browse
                if matches!(self.vault, VaultState::Ready { .. })
                    && self.vault_allows(VaultAction::Add) =>
            {
                vec![Effect::PickVaultIso]
            }
            VaultMessage::Picked(Some(path)) => {
                self.on_ready_vault(VaultAction::Add, Some(&path.display().to_string()))
            }
            VaultMessage::Update => self.on_ready_vault(VaultAction::Update, None),
            VaultMessage::Cancel => self.stop(Job::Vault),
            VaultMessage::Event(event) => self.on_vault_event(event),
            VaultMessage::Close
            | VaultMessage::Prepare
            | VaultMessage::Browse
            | VaultMessage::Picked(None) => Vec::new(),
        }
    }

    fn back_to_the_vault(&mut self) -> Effects {
        let shown = match &self.vault {
            VaultState::Confirming { disk_id, .. } | VaultState::Finished { disk_id, .. } => {
                disk_id.clone()
            }
            _ => return Vec::new(),
        };
        if self.vault_hold().is_none() && self.selected.as_ref() == Some(&shown) {
            return self.run_vault(shown, VaultAction::List, None);
        }
        self.vault = VaultState::Closed;
        Vec::new()
    }

    fn on_ready_vault(&mut self, action: VaultAction, iso: Option<&str>) -> Effects {
        let VaultState::Ready { disk_id, .. } = &self.vault else {
            return Vec::new();
        };
        if !self.vault_allows(action) || self.selected.as_ref() != Some(disk_id) {
            return Vec::new();
        }
        let disk_id = disk_id.clone();
        if self.is_internal(&disk_id) {
            self.vault = VaultState::Confirming {
                disk_id,
                action,
                iso: iso.map(str::to_owned),
            };
            return Vec::new();
        }
        self.run_vault(disk_id, action, iso)
    }

    fn on_vault_event(&mut self, event: Event) -> Effects {
        let VaultState::Busy {
            action,
            pid,
            phase,
            done,
            total,
            rate,
            ..
        } = &mut self.vault
        else {
            return Vec::new();
        };
        match event {
            Event::Started(new) => {
                *pid = Some(new);
                return self.process_known(Job::Vault);
            }
            Event::Progress {
                phase: p,
                done: d,
                total: t,
                rate: r,
                ..
            } => (*phase, *done, *total, *rate) = (Some(p), d, t, r),
            Event::Finished(outcome) => {
                let left = Left::by(*action, *pid, *phase, &outcome);
                let unheard = phase.is_none() && outcome.killed();
                self.vault_ended(outcome, left, unheard);
            }
        }
        Vec::new()
    }

    fn vault_ended(&mut self, outcome: Outcome, left: Option<Left>, unheard: bool) {
        let VaultState::Busy {
            disk_id, action, ..
        } = &self.vault
        else {
            return;
        };
        let (disk_id, action) = (disk_id.clone(), *action);
        log::info!(target: "bonk::gui", outcome = format!("{outcome:?}").as_str(); "vault command finished");
        let (outcome, left) = if unheard && self.stopping(Job::Vault) {
            (outcome.stopped(), Some(Left::Unchanged))
        } else {
            (outcome, left)
        };
        self.vault_left = left;
        self.vault = match (action, outcome) {
            (VaultAction::List, Outcome::Vault(VaultDone::Listed(images))) => {
                VaultState::Ready { disk_id, images }
            }
            (VaultAction::List, Outcome::Failed { code, .. })
                if code.as_deref() == Some(NOT_A_VAULT) =>
            {
                VaultState::NotVault { disk_id }
            }
            (_, outcome) => VaultState::Finished { disk_id, outcome },
        };
        self.ended(Job::Vault);
        if action != VaultAction::List {
            self.last_job = Some(Job::Vault);
        }
        self.follow_selection();
    }

    #[must_use]
    pub fn vault_equivalent(&self) -> Option<String> {
        let (action, disk_id, extra) = match &self.vault {
            VaultState::Confirming {
                disk_id,
                action,
                iso,
            } => (*action, disk_id, iso.as_deref()),
            VaultState::Ready { disk_id, .. } => (VaultAction::Add, disk_id, Some("<image.iso>")),
            VaultState::Busy {
                disk_id, action, ..
            } => (*action, disk_id, None),
            _ => return None,
        };
        let args = vault_args(
            action,
            disk_id,
            extra,
            self.is_internal(disk_id),
            self.show_internal,
            self.allow_virtual,
        );
        let shown: Vec<&str> = args
            .iter()
            .map(String::as_str)
            .filter(|arg| !["--progress", "json"].contains(arg))
            .collect();
        Some(format!("bonk {}", shown.join(" ")))
    }
}

#[cfg(test)]
mod left_tests;
#[cfg(test)]
mod tests;
