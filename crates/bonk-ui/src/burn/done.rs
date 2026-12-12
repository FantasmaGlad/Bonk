use bonk_hal::{Lang, format_size};
use bonk_ops::job::Tray;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Burned {
    pub bytes: u64,
    pub verified: bool,
    pub erased: bool,
    pub tray: Tray,
}

#[must_use]
pub fn burned(value: &Value) -> Option<Burned> {
    value["burned"].as_object()?;
    Some(Burned {
        bytes: value["image_bytes"].as_u64()?,
        verified: value["verified"].as_bool()?,
        erased: value["disc"]["erase"].as_bool()?,
        tray: serde_json::from_value(value["tray"].clone()).ok()?,
    })
}

#[must_use]
pub fn message(lang: Lang, done: &Burned) -> String {
    format!(
        "{} {} {}{}.{} {}",
        lang.pick("BURN FINISHED:", "GRAVURE TERMINÉE :"),
        format_size(done.bytes, lang),
        lang.pick("burned", "gravés"),
        if done.verified {
            lang.pick(", read back and verified", ", relus et vérifiés")
        } else {
            ""
        },
        if done.erased {
            lang.pick(
                " The data the disc held was erased.",
                " Les données que le disque contenait ont été effacées.",
            )
        } else {
            ""
        },
        tray_sentence(lang, &done.tray),
    )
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
