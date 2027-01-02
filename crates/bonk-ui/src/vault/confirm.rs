// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::{VaultAction, VaultState, VaultWords};
use crate::model::{Effects, Model, WRITE_DELAY};
use crate::text::after_delay;

pub struct VaultConfirmation {
    pub lines: Vec<String>,
    pub warning: Option<&'static str>,
    pub button: String,
    pub allowed: bool,
}

impl Model {
    pub(super) fn confirmed_vault(&mut self) -> Effects {
        match &self.vault {
            VaultState::Confirming {
                disk_id,
                action,
                iso,
                asked,
            } if self.vault_allows(*action)
                && asked.elapsed() >= WRITE_DELAY
                && self.selected.as_ref() == Some(disk_id) =>
            {
                let (disk_id, action, iso) = (disk_id.clone(), *action, iso.clone());
                self.run_vault(disk_id, action, iso.as_deref())
            }
            _ => Vec::new(),
        }
    }

    #[must_use]
    pub fn vault_confirmation(&self) -> Option<VaultConfirmation> {
        let VaultState::Confirming {
            disk_id,
            action,
            asked,
            ..
        } = &self.vault
        else {
            return None;
        };
        let words = VaultWords::new(self.lang);
        let disk = self.disks.iter().find(|disk| disk.id == *disk_id)?;
        let elapsed = asked.elapsed();
        let erases = *action == VaultAction::Prepare;
        let lines = [
            Some(crate::disk::summary(self.lang, disk)),
            self.is_internal(disk_id).then(|| words.internal.to_owned()),
        ];
        Some(VaultConfirmation {
            lines: lines.into_iter().flatten().collect(),
            warning: erases.then(|| crate::recap::warning(self.lang)),
            allowed: self.vault_allows(*action) && elapsed >= WRITE_DELAY,
            button: after_delay(
                self.lang,
                if erases {
                    words.erase
                } else {
                    words.write_internal
                },
                elapsed,
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::path::PathBuf;

    use bonk_hal::Lang;

    use super::*;
    use crate::model::Effect;
    use crate::vault::VaultMessage;

    fn with_an_internal_disk() -> Model {
        let internal = bonk_hal::Disk {
            id: "ata-x".to_owned(),
            path: "/dev/sda".to_owned(),
            model: "Inside".to_owned(),
            serial: None,
            size_bytes: 1 << 38,
            bus: bonk_hal::Bus::Sata,
            kind: bonk_hal::DiskKind::Physical,
            removable_flag: false,
            logical_block_size: None,
            location: None,
            fs_type: None,
            holders: Vec::new(),
            partitions: Vec::new(),
        };
        Model {
            disks: vec![internal],
            show_internal: true,
            lang: Lang::En,
            selected: Some("ata-x".to_owned()),
            ..Model::default()
        }
    }

    fn age(model: &mut Model) {
        if let VaultState::Confirming { asked, .. } = &mut model.vault {
            *asked -= WRITE_DELAY;
        }
    }

    #[test]
    fn a_vault_on_an_internal_disk_is_changed_only_once_confirmed() {
        let iso = PathBuf::from("/isos/arch.iso");
        for (message, action) in [
            (VaultMessage::Update, "update"),
            (VaultMessage::Picked(Some(iso)), "add"),
        ] {
            let mut model = with_an_internal_disk();
            model.vault = VaultState::Ready {
                disk_id: "ata-x".to_owned(),
                images: Vec::new(),
            };
            if matches!(message, VaultMessage::Picked(_)) {
                let _ = model.apply_vault(VaultMessage::Browse);
            }
            assert_eq!(model.apply_vault(message), []);
            age(&mut model);
            let asked = model.vault_confirmation().expect("a confirmation");
            assert_eq!(asked.button, "Write to this internal disk");
            assert_eq!(asked.lines.len(), 2);
            let shown = model.vault_equivalent().unwrap_or_default();
            assert!(shown.contains("--yes --force --show-internal"), "{shown}");
            let effects = model.apply_vault(VaultMessage::Confirm);
            assert!(
                matches!(&effects[..], [Effect::RunVault(args)]
                    if args[1] == action && args.contains(&"--force".to_owned())),
                "{effects:?}"
            );
        }
    }

    #[test]
    fn preparing_an_internal_disk_names_it_and_carries_force() {
        let mut model = with_an_internal_disk();
        let _ = model.apply_vault(VaultMessage::Open);
        assert!(
            !model
                .vault_equivalent()
                .unwrap_or_default()
                .contains("--force")
        );
        model.vault = VaultState::NotVault {
            disk_id: "ata-x".to_owned(),
        };
        let _ = model.apply_vault(VaultMessage::Prepare);
        let early = model.vault_confirmation().expect("a confirmation");
        assert!(!early.allowed, "{}", early.button);
        age(&mut model);
        let asked = model.vault_confirmation().expect("a confirmation");
        assert!(asked.allowed);
        assert_eq!(asked.button, "Erase and prepare");
        assert!(
            asked.lines[1].contains("internal disk"),
            "{:?}",
            asked.lines
        );
        assert!(
            asked
                .warning
                .is_some_and(|warning| warning.contains("erased"))
        );
        let effects = model.apply_vault(VaultMessage::Confirm);
        assert!(
            matches!(&effects[..], [Effect::RunVault(args)] if args.contains(&"--force".to_owned()))
        );
    }
}
