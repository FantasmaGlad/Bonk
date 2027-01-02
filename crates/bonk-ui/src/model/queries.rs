// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_catalog::search::Support;
use bonk_hal::{Disk, Eligibility, FilterOptions, Lang, evaluate};

use crate::command::{ViewOptions, WriteView, equivalent_commands};
use crate::source::ImageSource;
use crate::text;

use super::*;

impl Model {
    pub fn requested(&self) -> Option<(&str, Requested<'_>)> {
        use crate::catalog::{CatalogState, find_id};
        let id = self.requested.as_deref()?;
        let state = match &self.catalog {
            CatalogState::NotLoaded | CatalogState::Loading => Requested::Waiting,
            CatalogState::Failed(_) => Requested::CatalogFailed,
            CatalogState::Ready(systems) => match find_id(systems, id) {
                Some((_, choice)) if self.admits(choice) => Requested::Ready(choice),
                Some((_, choice)) => Requested::NotWritable(choice),
                None => Requested::Unknown,
            },
        };
        Some((id, state))
    }

    #[must_use]
    pub fn chosen_image_line(&self) -> Option<String> {
        let disk_chosen = self.write.disk_id().is_some();
        if let Some(ImageSource::Kept { path, .. }) = &self.library.chosen {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            return (!disk_chosen).then(|| text::kept_line(self.lang, &name));
        }
        let (id, state) = self.requested()?;
        text::requested_line(self.lang, id, state, disk_chosen)
    }

    pub(crate) fn write_view<'a>(
        &'a self,
        image: &'a str,
        hash: &'a str,
        raw: bool,
        mbr: bool,
        force: bool,
    ) -> WriteView<'a> {
        let image = image.trim();
        let catalog_id = self.catalog.image_id(image, hash);
        WriteView {
            image,
            hash,
            raw,
            mbr,
            force,
            file_name: self.catalog.file_name_of(image),
            hybrid: self.catalog.hybrid_of(image),
            catalog_id,
            anyway: self.anyway_for(catalog_id),
        }
    }

    pub fn view_options(&self) -> ViewOptions {
        ViewOptions {
            show_internal: self.show_internal,
            allow_virtual: self.allow_virtual,
            show_all: self.show_all,
            offline: self.offline,
            incognito: self.incognito_at_start,
            notify: self.notify,
        }
    }

    pub fn logged_equivalents(&self) -> String {
        let disk = self
            .selected
            .as_deref()
            .filter(|id| self.drive(id).is_none());
        equivalent_commands(self.view_options(), disk, None).join(" ; ")
    }

    pub fn equivalents(&self) -> Vec<String> {
        if let Some(vault) = self.vault_equivalent() {
            return vec![vault];
        }
        if let Some(burn) = self.burn_equivalents() {
            return burn;
        }
        let write = match &self.write {
            WriteState::Draft {
                disk_id,
                image,
                hash,
                raw,
                mbr,
                ..
            } => Some(self.write_view(image, hash, *raw, *mbr, self.is_internal(disk_id))),
            _ => None,
        };
        equivalent_commands(self.view_options(), self.selected.as_deref(), write)
    }

    pub fn entries(&self) -> Vec<(&Disk, Eligibility)> {
        let options = FilterOptions {
            show_internal: self.show_internal,
            allow_virtual: self.allow_virtual,
        };
        self.disks
            .iter()
            .map(|disk| (disk, evaluate(disk, options)))
            .filter(|(_, verdict)| self.show_all || verdict.is_writable())
            .collect()
    }

    pub fn offered(&self, id: &str) -> bool {
        self.entries()
            .iter()
            .any(|(disk, verdict)| disk.id == id && verdict.is_writable())
    }

    #[must_use]
    pub fn support(&self) -> Option<Support> {
        let id = self.selected.as_deref()?;
        if let Some(drive) = self.drive(id) {
            return self.burns(id).then_some(Support::Disc {
                free_bytes: drive.capacity_bytes,
            });
        }
        self.offered(id).then_some(Support::Drive)
    }

    #[must_use]
    pub fn transfer_running(&self) -> bool {
        matches!(self.write, WriteState::Running { .. })
            || self.vault.is_busy()
            || self.downloading()
    }

    pub fn is_target(&self, id: &str) -> bool {
        self.offered(id) || self.burns(id)
    }

    pub(crate) fn drop_lost_selection(&mut self) {
        let lost = self.selected.as_deref().is_some_and(|id| {
            !self.disks.iter().any(|disk| disk.id == id) && self.drive(id).is_none()
        });
        if lost {
            self.lose_selection();
        }
    }

    pub(crate) fn lose_selection(&mut self) {
        if self.selected.take().is_some() {
            self.auto_select = false;
        }
    }

    pub fn is_internal(&self, id: &str) -> bool {
        self.entries()
            .iter()
            .any(|(disk, verdict)| disk.id == id && verdict.is_internal())
    }

    pub fn internal_to_confirm(&self) -> Option<&Disk> {
        let id = self.write.disk_id().filter(|_| {
            self.confirming_internal && matches!(self.write, WriteState::Draft { .. })
        })?;
        self.disks
            .iter()
            .find(|disk| disk.id == id && self.is_internal(id))
    }

    pub fn status_line(&self, shown: usize) -> String {
        let every = REFRESH_EVERY.as_secs();
        let detected = self.disks.len();
        if self.error.is_some() {
            return match self.lang {
                Lang::En => format!("Detection failed. Automatic retry every {every} s."),
                Lang::Fr => {
                    format!(
                        "Détection en échec. Nouvelle tentative automatique toutes les {every} s."
                    )
                }
            };
        }
        if self.loading && !self.answered {
            return self
                .lang
                .pick("Detecting...", "Détection en cours...")
                .to_owned();
        }
        match self.lang {
            Lang::En => format!(
                "{shown} of {detected} detected disk(s) shown. Refreshes automatically every {every} s."
            ),
            Lang::Fr => format!(
                "{shown} disque(s) affiché(s) sur {detected} détecté(s). Actualisation automatique toutes les {every} s."
            ),
        }
    }
}
