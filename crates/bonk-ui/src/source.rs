// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::PathBuf;

use bonk_core::format::table::TableKind;

use crate::model::{Model, WriteState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSource {
    Catalog { url: String, sha256: String },
    File(PathBuf),
    Device { path: PathBuf, name: Option<String> },
    Kept { path: PathBuf, sha256: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceImage {
    path: String,
    pub name: Option<String>,
}

impl ImageSource {
    #[must_use]
    pub fn shows_options(&self) -> bool {
        !matches!(self, Self::Catalog { .. })
    }
}

impl Model {
    #[must_use]
    pub fn chosen_on_device(&self, image: &str) -> Option<&DeviceImage> {
        self.device_image
            .as_ref()
            .filter(|chosen| chosen.path == image.trim())
    }

    pub fn fill_draft(&mut self, source: &ImageSource) {
        let (shown, known) = match source {
            ImageSource::Catalog { url, sha256 } => (url.clone(), Some(sha256)),
            ImageSource::File(path) | ImageSource::Device { path, .. } => {
                (path.display().to_string(), None)
            }
            ImageSource::Kept { path, sha256 } => (path.display().to_string(), Some(sha256)),
        };
        if let ImageSource::Device { name, .. } = source {
            self.device_image = Some(DeviceImage {
                path: shown.clone(),
                name: name.clone().filter(|name| !name.trim().is_empty()),
            });
        }
        self.write.set_image(shown);
        let WriteState::Draft { hash, raw, mbr, .. } = &mut self.write else {
            return;
        };
        if let Some(sha256) = known {
            sha256.clone_into(hash);
            *raw = false;
            *mbr = TableKind::WINDOWS_DEFAULT == TableKind::Mbr;
        }
        if source.shows_options() {
            self.advanced = true;
        }
    }
}
