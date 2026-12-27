// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::{Lang, format_size};
use bonk_ops::job::{CopyCount, Tray};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Burned {
    pub bytes: u64,
    pub verified: bool,
    pub erased: bool,
    pub test: bool,
    pub copies: CopyCount,
    pub tray: Option<Tray>,
}

#[must_use]
pub fn burned(value: &Value) -> Option<Burned> {
    value["burned"].as_object()?;
    let count = |key: &str| u16::try_from(value["copies"][key].as_u64()?).ok();
    Some(Burned {
        bytes: value["image_bytes"].as_u64()?,
        verified: value["verified"].as_bool()?,
        erased: value["disc"]["erase"].as_bool()?,
        test: value["test"].as_bool()?,
        copies: CopyCount {
            asked: count("asked")?,
            burned: count("burned")?,
        },
        tray: match &value["tray"] {
            Value::Null => None,
            tray => Some(serde_json::from_value(tray.clone()).ok()?),
        },
    })
}

#[must_use]
pub fn message(lang: Lang, done: &Burned) -> String {
    let size = format_size(done.bytes, lang);
    if done.test {
        return match lang {
            Lang::En => format!(
                "TEST BURN FINISHED: the drive ran the burn of {size} with the laser off. Nothing was written to the disc."
            ),
            Lang::Fr => format!(
                "GRAVURE D'ESSAI TERMINÉE : le graveur a fait la gravure de {size} laser éteint. Rien n'a été écrit sur le disque."
            ),
        };
    }
    let head = format!(
        "{} {}{}.",
        lang.pick("BURN FINISHED:", "GRAVURE TERMINÉE :"),
        amount(lang, &size, done.copies),
        checked(lang, done),
    );
    let mut sentences = vec![head.as_str()];
    if done.copies.burned < done.copies.asked {
        sentences.push(lang.pick(
            "The other copies were not burned.",
            "Les autres copies n'ont pas été gravées.",
        ));
    }
    if done.erased {
        sentences.push(lang.pick(
            "The data the disc held was erased.",
            "Les données que le disque contenait ont été effacées.",
        ));
    }
    if let Some(tray) = &done.tray {
        sentences.push(tray_sentence(lang, tray));
    }
    sentences.join(" ")
}

fn amount(lang: Lang, size: &str, copies: CopyCount) -> String {
    let CopyCount { asked, burned } = copies;
    match (asked > 1, burned < asked, lang) {
        (false, _, Lang::En) => format!("{size} burned"),
        (false, _, Lang::Fr) => format!("{size} gravés"),
        (true, false, Lang::En) => format!("{burned} discs of {size} burned"),
        (true, false, Lang::Fr) => format!("{burned} disques de {size} gravés"),
        (true, true, Lang::En) => format!("{burned} of {asked} discs of {size} burned"),
        (true, true, Lang::Fr) => format!("{burned} sur {asked} disques de {size} gravés"),
    }
}

fn checked(lang: Lang, done: &Burned) -> &'static str {
    match (done.verified, done.copies.asked > 1) {
        (false, _) => "",
        (true, false) => lang.pick(", read back and verified", ", relus et vérifiés"),
        (true, true) => lang.pick(", each read back and verified", ", chacun relu et vérifié"),
    }
}

fn tray_sentence(lang: Lang, tray: &Tray) -> &'static str {
    match tray {
        Tray::Reloaded => lang.pick(
            "The disc was ejected and loaded back: the system reads what was burned.",
            "Le disque a été éjecté puis rechargé : le système lit ce qui a été gravé.",
        ),
        Tray::Ejected => lang.pick(
            "The tray is open: push the disc back in so the system reads what was burned.",
            "Le tiroir est ouvert : repoussez le disque pour que le système lise ce qui a été gravé.",
        ),
        Tray::Kept => lang.pick(
            "The drive does not eject on command: eject and reinsert the disc so the system reads what was burned.",
            "Le graveur ne s'éjecte pas sur commande : éjectez puis réinsérez le disque pour que le système lise ce qui a été gravé.",
        ),
        Tray::Failed { .. } => lang.pick(
            "The disc was not reloaded: eject and reinsert it so the system reads what was burned.",
            "Le disque n'a pas été rechargé : éjectez-le puis réinsérez-le pour que le système lise ce qui a été gravé.",
        ),
    }
}
