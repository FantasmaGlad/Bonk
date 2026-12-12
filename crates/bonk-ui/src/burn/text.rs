use std::time::Duration;

use bonk_hal::{Lang, bus_label};
use bonk_ops::job::{DriveInfo, InsertedDisc};

use crate::model::WRITE_DELAY;
use crate::text::seconds_left;

#[must_use]
pub fn heading(lang: Lang) -> &'static str {
    lang.pick("DISC BURNERS", "GRAVEURS")
}

#[must_use]
pub fn badge(lang: Lang, drive: &DriveInfo) -> &'static str {
    if drive.records.is_empty() {
        lang.pick("READS ONLY", "LECTURE SEULE")
    } else {
        lang.pick("BURNER", "GRAVEUR")
    }
}

#[must_use]
pub fn facts(lang: Lang, drive: &DriveInfo) -> String {
    let mut parts = Vec::new();
    if !drive.families.is_empty() {
        parts.push(drive.families.join(", "));
    }
    parts.push(bus_label(drive.bus, lang).to_uppercase());
    parts.join("   ")
}

#[must_use]
pub fn disc_line(lang: Lang, drive: &DriveInfo) -> String {
    let Some(disc) = &drive.disc else {
        return lang
            .pick("No disc in the drive", "Aucun disque dans le graveur")
            .to_owned();
    };
    format!(
        "{} {}{}",
        lang.pick("Disc:", "Disque :"),
        disc.kind
            .unwrap_or(lang.pick("unknown kind", "nature inconnue")),
        state_text(lang, disc),
    )
}

fn state_text(lang: Lang, disc: &InsertedDisc) -> &'static str {
    match disc.state {
        Some("blank") => lang.pick(", blank", ", vierge"),
        Some("appendable") => lang.pick(
            ", holds data and can take more",
            ", contient des données et peut en recevoir",
        ),
        Some("complete") => lang.pick(", holds data", ", contient des données"),
        _ => "",
    }
}

#[must_use]
pub fn details(lang: Lang, drive: &DriveInfo) -> Vec<String> {
    let mut lines = vec![format!("{}  {}", drive.path, drive.id)];
    if !drive.records.is_empty() {
        lines.push(format!(
            "{} {}",
            lang.pick("Records:", "Grave :"),
            drive.records.join(", ")
        ));
    }
    if !drive.mount_points.is_empty() {
        lines.push(format!(
            "{} {} {}",
            lang.pick("Mounted on", "Monté sur"),
            drive.mount_points.join(", "),
            lang.pick("(unmounted before the burn)", "(démonté avant la gravure)"),
        ));
    }
    lines
}

#[must_use]
pub fn title(lang: Lang) -> &'static str {
    lang.pick(
        "BURN AN IMAGE TO THE DISC IN THIS DRIVE",
        "GRAVER UNE IMAGE SUR LE DISQUE DE CE GRAVEUR",
    )
}

#[must_use]
pub fn image_hint(lang: Lang) -> &'static str {
    lang.pick(
        "Path of the image on this computer (.iso)",
        "Chemin de l'image sur cet ordinateur (.iso)",
    )
}

#[must_use]
pub fn hash_hint(lang: Lang) -> &'static str {
    lang.pick(
        "SHA-256 hash of the file (optional)",
        "Empreinte SHA-256 du fichier (facultative)",
    )
}

#[must_use]
pub fn erase_label(lang: Lang) -> &'static str {
    lang.pick(
        "Erase a rewritable disc that holds data, then burn",
        "Effacer un disque réinscriptible qui contient des données, puis graver",
    )
}

#[must_use]
pub fn drive_line(lang: Lang, drive: &DriveInfo) -> String {
    format!("{} {}", lang.pick("Drive:", "Graveur :"), drive.model)
}

#[must_use]
pub fn warning(lang: Lang, erase: bool) -> &'static str {
    if erase {
        lang.pick(
            "The data on a rewritable disc will be erased. This cannot be undone. An interrupted burn leaves a write-once disc unusable.",
            "Les données d'un disque réinscriptible seront effacées. Cette action est irréversible. Une gravure interrompue rend inutilisable un disque inscriptible une seule fois.",
        )
    } else {
        lang.pick(
            "A write-once disc is burned a single time: an interrupted burn leaves it unusable.",
            "Un disque inscriptible une seule fois ne se grave qu'une fois : une gravure interrompue le rend inutilisable.",
        )
    }
}

#[must_use]
pub fn button(lang: Lang, elapsed: Duration, image_empty: bool) -> String {
    if image_empty {
        lang.pick(
            "Burn this disc (choose an image)",
            "Graver ce disque (choisir une image)",
        )
        .to_owned()
    } else if elapsed < WRITE_DELAY {
        let remaining = seconds_left(elapsed);
        match lang {
            Lang::En => format!("Burn this disc (in {remaining} s)"),
            Lang::Fr => format!("Graver ce disque (dans {remaining} s)"),
        }
    } else {
        lang.pick("Burn this disc", "Graver ce disque").to_owned()
    }
}

#[must_use]
pub fn address_refusal(lang: Lang) -> &'static str {
    lang.pick(
        "A disc is burned from an image of the list or from a file on this computer.",
        "Un disque se grave depuis une image de la liste ou depuis un fichier de cet ordinateur.",
    )
}

#[must_use]
pub fn hash_refusal(lang: Lang) -> &'static str {
    lang.pick(
        "A burn takes the SHA-256 hash itself, 64 hexadecimal characters.",
        "Une gravure prend l'empreinte SHA-256 elle-même, 64 caractères hexadécimaux.",
    )
}

#[must_use]
pub fn side_hint(lang: Lang) -> &'static str {
    lang.pick(
        "Choose a disk to write an image to it, or a burner to burn it to a disc.",
        "Choisissez un disque pour y écrire une image, ou un graveur pour la graver sur un disque.",
    )
}
