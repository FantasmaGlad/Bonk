// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_catalog::search::Support;
use bonk_hal::Lang;

use crate::catalog::{Choice, System};

use super::{desktop_label, media_label};

#[must_use]
pub fn writable_count(system: &System, support: Option<Support>, lang: Lang) -> String {
    let count = system
        .choices
        .iter()
        .filter(|choice| choice.goes_to(support))
        .count();
    let burn = matches!(support, Some(Support::Disc { .. }));
    match (count, burn, lang) {
        (1, false, _) => lang.pick("1 image to write", "1 image à écrire").to_owned(),
        (1, true, _) => lang.pick("1 image to burn", "1 image à graver").to_owned(),
        (n, false, Lang::En) => format!("{n} images to write"),
        (n, false, Lang::Fr) => format!("{n} images à écrire"),
        (n, true, Lang::En) => format!("{n} images to burn"),
        (n, true, Lang::Fr) => format!("{n} images à graver"),
    }
}

#[must_use]
pub fn variant_facts(choice: &Choice, lang: Lang) -> String {
    [
        choice.desktop.as_deref().map(|id| desktop_label(id, lang)),
        Some(media_label(&choice.media, lang)),
        choice.note.clone(),
        choice.proof(lang),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}
