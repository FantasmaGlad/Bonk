// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::{Disk, Lang, format_size};

use crate::catalog::{CatalogState, find_url};
use crate::model::Model;

impl Model {
    #[must_use]
    pub fn image_line(&self, image: &str) -> String {
        match self.chosen_on_device(image) {
            Some(chosen) => device_line(self.lang, chosen.name.as_deref()),
            None => image_line(self.lang, &self.catalog, image),
        }
    }
}

fn device_line(lang: Lang, name: Option<&str>) -> String {
    let unnamed = lang.pick(
        "file chosen on this device",
        "fichier choisi sur cet appareil",
    );
    format!(
        "{} {}",
        lang.pick("Image:", "Image :"),
        name.unwrap_or(unnamed)
    )
}

fn image_line(lang: Lang, catalog: &CatalogState, image: &str) -> String {
    let image = image.trim();
    let name = if image.is_empty() {
        lang.pick("none chosen yet", "aucune choisie pour l'instant")
            .to_owned()
    } else if let CatalogState::Ready(systems) = catalog
        && let Some((_, choice)) = find_url(systems, image)
    {
        format!("{} {}", choice.name, choice.title(lang))
    } else {
        image.rsplit(['/', '\\']).next().unwrap_or(image).to_owned()
    };
    format!("{} {name}", lang.pick("Image:", "Image :"))
}

#[must_use]
pub fn disk_line(lang: Lang, disk: &Disk) -> String {
    format!(
        "{} {}, {}",
        lang.pick("Erased disk:", "Disque effacé :"),
        disk.model,
        format_size(disk.size_bytes, lang)
    )
}

#[must_use]
pub fn target_line(lang: Lang, disk: &Disk) -> String {
    format!(
        "{} {}, {}",
        lang.pick("Disk:", "Disque :"),
        disk.model,
        format_size(disk.size_bytes, lang)
    )
}

#[must_use]
pub fn warning(lang: Lang) -> &'static str {
    lang.pick(
        "All the data on this disk will be erased. This cannot be undone.",
        "Toutes les données de ce disque seront effacées. Cette action est irréversible.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_takes_its_catalog_name_or_else_its_file_name() {
        let none = CatalogState::NotLoaded;
        assert_eq!(
            image_line(Lang::Fr, &none, "  "),
            "Image : aucune choisie pour l'instant"
        );
        assert_eq!(
            image_line(Lang::En, &none, "/home/alice/images/debian-12.iso"),
            "Image: debian-12.iso"
        );
        assert_eq!(
            image_line(Lang::En, &none, "C:\\isos\\arch.iso"),
            "Image: arch.iso"
        );
    }
}
