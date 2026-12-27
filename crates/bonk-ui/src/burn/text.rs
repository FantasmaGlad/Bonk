// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Duration;

use bonk_core::write::CopyNumber;
use bonk_hal::{Lang, bus_label, either};
use bonk_ops::job::{BurnRefusal, DriveInfo, InsertedDisc, OptionRefusal, test_discs};

use super::{BurnState, Choice, Entry, Fault, Refusal};
use crate::errors::technical;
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
pub fn test_label(lang: Lang) -> &'static str {
    lang.pick(
        "Test burn: the drive runs the whole burn with the laser off and writes nothing",
        "Gravure d'essai : le graveur fait toute la gravure laser éteint et n'écrit rien",
    )
}

#[must_use]
pub fn speed_label(lang: Lang) -> &'static str {
    lang.pick("Speed, 4 for 4x", "Vitesse, 4 pour 4x")
}

#[must_use]
pub fn speed_hint(lang: Lang) -> &'static str {
    lang.pick("chosen by the drive", "choisie par le graveur")
}

#[must_use]
pub fn copies_label(lang: Lang) -> &'static str {
    lang.pick(
        "Copies: after each disc, the tray opens for the next blank one",
        "Copies : après chaque disque, le tiroir s'ouvre pour le disque vierge suivant",
    )
}

#[must_use]
pub fn copies_hint(lang: Lang) -> &'static str {
    lang.pick("1 by default", "1 par défaut")
}

#[must_use]
pub fn verify_label(lang: Lang) -> &'static str {
    lang.pick(
        "Read the disc back and compare it with the image after the burn",
        "Relire le disque et le comparer à l'image après la gravure",
    )
}

#[must_use]
pub fn warnings(lang: Lang, burn: &BurnState) -> Vec<String> {
    let first = if burn.test {
        lang.pick(
            "Test burn: nothing will be written to the disc.",
            "Gravure d'essai : rien ne sera écrit sur le disque.",
        )
    } else {
        warning(lang, burn.erase)
    };
    let mut lines = vec![first.to_owned()];
    if let Ok(choice) = burn.choice() {
        lines.extend(chosen(lang, choice));
    }
    if !burn.verify {
        lines.push(
            lang.pick(
                "The disc will not be read back or compared with the image: a faulty burn will go unnoticed.",
                "Le disque ne sera ni relu ni comparé à l'image : une gravure défectueuse passera inaperçue.",
            )
            .to_owned(),
        );
    }
    lines
}

fn chosen(lang: Lang, choice: Choice) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(speed) = choice.options.speed {
        lines.push(match lang {
            Lang::En => format!("Speed asked of the drive: {speed}x."),
            Lang::Fr => format!("Vitesse demandée au graveur : {speed}x."),
        });
    }
    let copies = choice.copies;
    if copies > 1 && !choice.options.test {
        lines.push(match lang {
            Lang::En => format!(
                "{copies} discs will be burned one after the other: insert a blank disc each time the tray opens."
            ),
            Lang::Fr => format!(
                "{copies} disques seront gravés l'un après l'autre : insérez un disque vierge à chaque ouverture du tiroir."
            ),
        });
    }
    lines
}

#[must_use]
pub fn refusal(lang: Lang, refusal: Refusal) -> String {
    match (refusal, lang) {
        (Refusal::Entry(entry, fault), _) => entry_refusal(lang, entry, fault),
        (Refusal::Burn(refused), Lang::En) => sentence(refused),
        (Refusal::Burn(refused), Lang::Fr) => french(refused),
    }
}

fn entry_refusal(lang: Lang, entry: Entry, fault: Fault) -> String {
    let max = u16::MAX;
    match (entry, fault, lang) {
        (Entry::Speed, Fault::NotWhole, _) => lang
            .pick(
                "The speed is a whole number, 4 for 4x.",
                "La vitesse est un nombre entier, 4 pour 4x.",
            )
            .to_owned(),
        (Entry::Copies, Fault::NotWhole, _) => lang
            .pick(
                "The number of copies is a whole number.",
                "Le nombre de copies est un nombre entier.",
            )
            .to_owned(),
        (Entry::Speed, Fault::TooLarge, Lang::En) => format!("The speed goes up to {max}."),
        (Entry::Speed, Fault::TooLarge, Lang::Fr) => format!("La vitesse va jusqu'à {max}."),
        (Entry::Copies, Fault::TooLarge, Lang::En) => {
            format!("The number of copies goes up to {max}.")
        }
        (Entry::Copies, Fault::TooLarge, Lang::Fr) => {
            format!("Le nombre de copies va jusqu'à {max}.")
        }
    }
}

fn sentence(core: impl std::fmt::Display) -> String {
    format!("{}.", technical(&core.to_string()))
}

fn french(refusal: BurnRefusal) -> String {
    let text = match refusal {
        BurnRefusal::TestDisc(kind) => {
            return format!(
                "Un disque {} ne se grave pas en mode essai : une gravure d'essai prend un disque vierge {}.",
                kind.label,
                either(&test_discs(), Lang::Fr)
            );
        }
        BurnRefusal::NoCopy => "Une gravure fait une copie ou plus.",
        BurnRefusal::TestCopies => "Une gravure d'essai n'écrit rien : elle ne fait aucune copie.",
        BurnRefusal::Options(OptionRefusal::TestErase) => {
            "Une gravure d'essai n'écrit rien : elle n'efface rien."
        }
        BurnRefusal::Options(OptionRefusal::NoSpeed) => {
            "Une vitesse de gravure est un multiple de 1x, à partir de 1."
        }
    };
    text.to_owned()
}

#[must_use]
pub fn copy_line(lang: Lang, copy: CopyNumber) -> String {
    let CopyNumber { number, of } = copy;
    match lang {
        Lang::En => format!("Disc {number} of {of}"),
        Lang::Fr => format!("Disque {number} sur {of}"),
    }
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
