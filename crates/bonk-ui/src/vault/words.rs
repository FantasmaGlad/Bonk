// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Lang;

use super::VaultAction;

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
