// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::PathBuf;

use bonk_core::write::Phase;
use bonk_hal::Lang;

use crate::event::{Event, Outcome, VaultDone};
use crate::model::{Effect, Effects, Model, WriteState};

mod confirm;

pub use confirm::VaultConfirmation;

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
}

pub struct VaultWords {
    pub title: &'static str,
    pub not_vault: &'static str,
    pub secure_boot: &'static str,
    pub prepare: &'static str,
    pub erase: &'static str,
    pub internal: &'static str,
    pub write_internal: &'static str,
    pub empty: &'static str,
    pub add: &'static str,
    pub update: &'static str,
    pub open: &'static str,
    pub offline: &'static str,
}

impl VaultWords {
    #[must_use]
    pub fn new(lang: Lang) -> Self {
        Self {
            title: lang.pick(
                "VAULT: SEVERAL ISO IMAGES ON ONE DRIVE",
                "COFFRE : PLUSIEURS IMAGES ISO SUR UNE CLÉ",
            ),
            not_vault: lang.pick(
                "This disk is not a vault. Preparing it erases everything on it, then any ISO copied to it shows in a boot menu.",
                "Ce disque n'est pas un coffre. Le préparer efface tout son contenu ; ensuite, chaque ISO copiée dessus apparaît dans un menu de démarrage.",
            ),
            secure_boot: lang.pick(
                "The vault starts with Secure Boot turned off in the PC settings. On Windows encrypted with BitLocker, suspend BitLocker before changing Secure Boot.",
                "Le coffre démarre Secure Boot désactivé dans le réglage du PC. Sous Windows chiffré par BitLocker, suspendre BitLocker avant de changer Secure Boot.",
            ),
            prepare: lang.pick("Prepare as a vault...", "Préparer en coffre..."),
            erase: lang.pick("Erase and prepare", "Effacer et préparer"),
            internal: lang.pick(
                "WARNING: this internal disk is part of this machine.",
                "ATTENTION : ce disque interne fait partie de cette machine.",
            ),
            write_internal: lang.pick(
                "Write to this internal disk",
                "Écrire sur ce disque interne",
            ),
            empty: lang.pick("No ISO image yet.", "Aucune image ISO pour l'instant."),
            add: lang.pick("Add an ISO...", "Ajouter une ISO..."),
            update: lang.pick("Update GRUB", "Mettre à jour GRUB"),
            open: lang.pick(
                "Use as a vault (several ISO images)...",
                "Utiliser comme coffre (plusieurs images ISO)...",
            ),
            offline: lang.pick(
                "Offline mode: preparing a vault or updating GRUB needs the catalog.",
                "Mode hors ligne : préparer un coffre ou mettre à jour GRUB demande le catalogue.",
            ),
        }
    }

    #[must_use]
    pub fn busy(lang: Lang, action: VaultAction) -> &'static str {
        match action {
            VaultAction::List => lang.pick("Reading the drive...", "Lecture de la clé..."),
            VaultAction::Prepare => lang.pick("Preparing the vault...", "Préparation du coffre..."),
            VaultAction::Add => lang.pick("Adding the ISO...", "Ajout de l'ISO..."),
            VaultAction::Update => lang.pick(
                "Updating GRUB and the menu...",
                "Mise à jour de GRUB et du menu...",
            ),
        }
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
}

#[derive(Debug, Clone)]
pub enum VaultMessage {
    Open,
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
        if matches!(action, VaultAction::Prepare | VaultAction::Update) && self.network_closed() {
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
        if let Some(proxy) = self.proxy() {
            args.extend(["--proxy".to_owned(), proxy.to_owned()]);
        }
        log::info!(target: "bonk::gui", action = action.name(); "vault command");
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
        let writing = matches!(self.write, WriteState::Running { .. });
        match message {
            VaultMessage::Open => match self.selected.clone() {
                Some(disk_id) if !writing && !self.vault.is_busy() => {
                    self.run_vault(disk_id, VaultAction::List, None)
                }
                _ => Vec::new(),
            },
            VaultMessage::Close if !self.vault.is_busy() => {
                self.vault = VaultState::Closed;
                Vec::new()
            }
            VaultMessage::Prepare | VaultMessage::Update if self.offline => Vec::new(),
            VaultMessage::Prepare => {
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
            VaultMessage::Confirm => self.confirmed_vault(writing),
            VaultMessage::Browse if matches!(self.vault, VaultState::Ready { .. }) => {
                vec![Effect::PickVaultIso]
            }
            VaultMessage::Picked(Some(path)) => {
                self.on_ready_vault(VaultAction::Add, Some(&path.display().to_string()))
            }
            VaultMessage::Update => self.on_ready_vault(VaultAction::Update, None),
            VaultMessage::Cancel => match &self.vault {
                VaultState::Busy { pid: Some(pid), .. } => vec![Effect::CancelWrite(*pid)],
                _ => Vec::new(),
            },
            VaultMessage::Event(event) => self.on_vault_event(event),
            VaultMessage::Close | VaultMessage::Browse | VaultMessage::Picked(None) => Vec::new(),
        }
    }

    fn on_ready_vault(&mut self, action: VaultAction, iso: Option<&str>) -> Effects {
        match &self.vault {
            VaultState::Ready { disk_id, .. }
                if !matches!(self.write, WriteState::Running { .. }) =>
            {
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
            _ => Vec::new(),
        }
    }

    fn on_vault_event(&mut self, event: Event) -> Effects {
        let VaultState::Busy {
            disk_id,
            action,
            pid,
            phase,
            done,
            total,
            rate,
        } = &mut self.vault
        else {
            return Vec::new();
        };
        match event {
            Event::Started(new) => *pid = Some(new),
            Event::Progress {
                phase: p,
                done: d,
                total: t,
                rate: r,
                ..
            } => (*phase, *done, *total, *rate) = (Some(p), d, t, r),
            Event::Finished(outcome) => {
                let disk_id = disk_id.clone();
                log::info!(target: "bonk::gui", outcome = format!("{outcome:?}").as_str(); "vault command finished");
                self.vault = match (*action, outcome) {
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
            }
        }
        Vec::new()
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
mod tests {
    #![allow(clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::event::parse_line;

    fn model_on(disk: &str) -> Model {
        Model {
            selected: Some(disk.to_owned()),
            ..Model::default()
        }
    }

    fn finish(model: &mut Model, line: &str) {
        let event = parse_line(line).expect("line parsed");
        let _ = model.apply_vault(VaultMessage::Event(event));
    }

    #[test]
    fn disk_without_a_vault_is_prepared_in_two_steps() {
        let mut model = model_on("usb-a");
        let effects = model.apply_vault(VaultMessage::Open);
        assert_eq!(
            effects,
            [Effect::RunVault(
                ["vault", "list", "usb-a", "--progress", "json"]
                    .map(str::to_owned)
                    .to_vec()
            )]
        );
        finish(
            &mut model,
            r#"{"event":"error","code":"E7003","message":"no Bonk vault on this disk"}"#,
        );
        assert!(matches!(model.vault, VaultState::NotVault { .. }));
        assert!(model.apply_vault(VaultMessage::Confirm).is_empty());
        let _ = model.apply_vault(VaultMessage::Prepare);
        assert_eq!(
            model.vault_equivalent().as_deref(),
            Some("bonk vault init usb-a --yes")
        );
        let effects = model.apply_vault(VaultMessage::Confirm);
        assert!(matches!(&effects[..], [Effect::RunVault(args)] if args[1] == "init"));
        finish(
            &mut model,
            r#"{"event":"result","vault_label":"BonkVault","verified":true}"#,
        );
        assert!(matches!(
            model.vault,
            VaultState::Finished {
                outcome: Outcome::Vault(VaultDone::Prepared),
                ..
            }
        ));
    }

    #[test]
    fn offline_neither_prepares_nor_updates_grub() {
        let mut model = Model {
            offline: true,
            ..model_on("usb-a")
        };
        model.vault = VaultState::NotVault {
            disk_id: "usb-a".to_owned(),
        };
        assert!(model.apply_vault(VaultMessage::Prepare).is_empty());
        assert!(matches!(model.vault, VaultState::NotVault { .. }));
        model.vault = VaultState::Confirming {
            disk_id: "usb-a".to_owned(),
            action: VaultAction::Prepare,
            iso: None,
        };
        assert!(model.apply_vault(VaultMessage::Confirm).is_empty());
        model.vault = VaultState::Ready {
            disk_id: "usb-a".to_owned(),
            images: Vec::new(),
        };
        assert!(model.apply_vault(VaultMessage::Update).is_empty());
        let effects =
            model.apply_vault(VaultMessage::Picked(Some(PathBuf::from("/isos/arch.iso"))));
        assert!(matches!(&effects[..], [Effect::RunVault(args)] if args[1] == "add"));
    }

    #[test]
    fn vault_lists_its_isos_then_adds_one() {
        let mut model = model_on("usb-a");
        let _ = model.apply_vault(VaultMessage::Open);
        finish(
            &mut model,
            r#"{"event":"result","images":[{"path":"debian-live.iso","size_bytes":1500000000}]}"#,
        );
        let VaultState::Ready { images, .. } = &model.vault else {
            panic!("listed vault expected: {:?}", model.vault);
        };
        assert_eq!(images, &[("debian-live.iso".to_owned(), 1_500_000_000)]);
        assert_eq!(
            model.apply_vault(VaultMessage::Browse),
            [Effect::PickVaultIso]
        );
        let effects =
            model.apply_vault(VaultMessage::Picked(Some(PathBuf::from("/isos/arch.iso"))));
        assert!(
            matches!(&effects[..], [Effect::RunVault(args)] if args[1] == "add" && args[3] == "/isos/arch.iso")
        );
        let _ = model.apply_vault(VaultMessage::Event(Event::Started(42)));
        let _ = model.apply_vault(VaultMessage::Event(Event::Progress {
            phase: Phase::Write,
            done: 1 << 20,
            total: Some(4 << 20),
            rate: 2_000_000.0,
            copy: None,
        }));
        assert!(
            matches!(model.vault, VaultState::Busy { rate, .. } if (rate - 2_000_000.0).abs() < f64::EPSILON)
        );
        assert_eq!(
            model.apply_vault(VaultMessage::Cancel),
            [Effect::CancelWrite(42)]
        );
        finish(
            &mut model,
            r#"{"event":"result","name":"arch.iso","size_bytes":1300000000,"family":"arch","verified":true}"#,
        );
        assert!(matches!(
            &model.vault,
            VaultState::Finished { outcome: Outcome::Vault(VaultDone::Added { name, .. }), .. } if name == "arch.iso"
        ));
    }

    #[test]
    fn running_write_keeps_the_vault_closed() {
        let mut model = model_on("usb-a");
        model.write = WriteState::Running {
            disk_id: "usb-a".to_owned(),
            pid: None,
            phase: Phase::Write,
            done: 0,
            total: None,
            rate: 0.0,
            copy: None,
        };
        assert!(model.apply_vault(VaultMessage::Open).is_empty());
        assert!(matches!(model.vault, VaultState::Closed));
    }

    #[test]
    fn update_read_from_its_result() {
        assert_eq!(
            parse_line(r#"{"event":"result","up_to_date":false,"updated":true,"verified":true}"#),
            Some(Event::Finished(Outcome::Vault(VaultDone::Updated {
                changed: true
            })))
        );
        assert!(matches!(
            parse_line(r#"{"event":"result","write":{"bytes":5},"verify":{}}"#),
            Some(Event::Finished(Outcome::Done { bytes: 5, .. }))
        ));
    }
}
