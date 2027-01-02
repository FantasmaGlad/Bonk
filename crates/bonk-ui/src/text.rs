// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Duration;

use bonk_core::write::Phase;
use bonk_hal::{Lang, format_size};

use crate::model::{Requested, WRITE_DELAY};

#[must_use]
pub fn seconds_left(elapsed: Duration) -> u64 {
    let left = WRITE_DELAY.saturating_sub(elapsed);
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}

#[must_use]
pub fn after_delay(lang: Lang, label: &str, elapsed: Duration) -> String {
    match seconds_left(elapsed) {
        0 => label.to_owned(),
        left => format!("{label} ({} {left} s)", lang.pick("in", "dans")),
    }
}

#[must_use]
pub fn options_button(lang: Lang, open: bool) -> &'static str {
    if open {
        lang.pick(
            "Hide the manual image and options",
            "Masquer l'image manuelle et les options",
        )
    } else {
        lang.pick("Other image or options...", "Autre image ou options...")
    }
}

#[must_use]
pub fn write_button(lang: Lang, elapsed: Duration, image_empty: bool) -> String {
    if image_empty {
        lang.pick(
            "Write and erase this disk (choose an image)",
            "Écrire et effacer ce disque (choisir une image)",
        )
        .to_owned()
    } else {
        let label = lang.pick("Write and erase this disk", "Écrire et effacer ce disque");
        after_delay(lang, label, elapsed)
    }
}

#[must_use]
pub(crate) fn kept_line(lang: Lang, file_name: &str) -> String {
    match lang {
        Lang::En => format!("{file_name} is chosen: select the disk to write it to."),
        Lang::Fr => format!("{file_name} est choisie : sélectionnez le disque où l'écrire."),
    }
}

#[must_use]
pub(crate) fn requested_line(
    lang: Lang,
    id: &str,
    state: Requested<'_>,
    disk_chosen: bool,
) -> Option<String> {
    Some(match (state, lang) {
        (Requested::Ready(_), _) if disk_chosen => return None,
        (Requested::Ready(choice), Lang::En) => format!(
            "{} {} is chosen: select the disk to write it to.",
            choice.name,
            choice.title(lang)
        ),
        (Requested::Ready(choice), Lang::Fr) => format!(
            "{} {} est choisi : sélectionnez le disque où l'écrire.",
            choice.name,
            choice.title(lang)
        ),
        (Requested::Waiting, Lang::En) => format!("Reading the catalog to find {id}..."),
        (Requested::Waiting, Lang::Fr) => format!("Lecture du catalogue pour trouver {id}..."),
        (Requested::NotWritable(choice), Lang::En) => format!(
            "{} {} cannot be fetched and written to a drive by Bonk.",
            choice.name,
            choice.title(lang)
        ),
        (Requested::NotWritable(choice), Lang::Fr) => format!(
            "{} {} ne peut pas être récupéré et écrit sur une clé par Bonk.",
            choice.name,
            choice.title(lang)
        ),
        (Requested::Unknown, Lang::En) => format!("The catalog has no image named {id}."),
        (Requested::Unknown, Lang::Fr) => format!("Le catalogue n'a pas d'image nommée {id}."),
        (Requested::CatalogFailed, Lang::En) => {
            format!("The catalog could not be read: {id} is not chosen.")
        }
        (Requested::CatalogFailed, Lang::Fr) => {
            format!("Le catalogue n'a pas pu être lu : {id} n'est pas choisi.")
        }
    })
}

#[must_use]
pub fn step(lang: Lang, phase: Phase) -> &'static str {
    bonk_hal::notify::step_label(lang, phase)
}

#[must_use]
pub fn progress(
    lang: Lang,
    phase: Phase,
    done: u64,
    total: Option<u64>,
    rate: f64,
) -> (String, f32) {
    if !bonk_hal::notify::counts_bytes(phase, done, total) {
        return (format!("{}...", step(lang, phase)), 0.0);
    }
    let fraction = total
        .filter(|t| *t > 0)
        .map_or(0.0, |t| (done as f32 / t as f32).clamp(0.0, 1.0));
    let line = format!(
        "{}{} {}{}  ({}/s)",
        step(lang, phase),
        lang.pick(":", " :"),
        format_size(done, lang),
        total.map_or_else(String::new, |t| format!(
            " {} {}",
            lang.pick("of", "sur"),
            format_size(t, lang)
        )),
        format_size(rate as u64, lang),
    );
    (line, fraction)
}
