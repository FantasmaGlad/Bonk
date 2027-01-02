// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;

use super::{Notice, Step};
use crate::{Lang, format_size};

pub(super) fn notice(step: &Step, lang: Lang) -> Notice {
    let (title, body, percent) = match step {
        Step::Progress { phase, done, total } => progress(lang, *phase, *done, *total),
        Step::Failed { message } => (
            lang.pick("Failed", "Échec").to_owned(),
            first_line(message),
            None,
        ),
        Step::Cancelled => (
            lang.pick("Cancelled", "Annulé").to_owned(),
            lang.pick("Stopped at your request.", "Arrêté à votre demande.")
                .to_owned(),
            None,
        ),
        done => {
            let (title, body) = success(done, lang);
            (title.to_owned(), body, Some(100))
        }
    };
    Notice {
        title,
        body,
        percent,
        last: !matches!(step, Step::Progress { .. }),
    }
}

fn progress(
    lang: Lang,
    phase: Phase,
    done: u64,
    total: Option<u64>,
) -> (String, String, Option<u8>) {
    let percent = total.filter(|total| *total > 0).map(|total| {
        u8::try_from(done.saturating_mul(100) / total)
            .unwrap_or(100)
            .min(100)
    });
    let body = match (percent, total) {
        (Some(percent), Some(total)) => {
            format!(
                "{percent} % · {} / {}",
                format_size(done, lang),
                format_size(total, lang)
            )
        }
        _ if !counts_bytes(phase, done, total) => String::new(),
        _ => format_size(done, lang),
    };
    (step_label(lang, phase).to_owned(), body, percent)
}

fn success(step: &Step, lang: Lang) -> (&'static str, String) {
    let fixed = |en: &'static str, fr: &'static str| lang.pick(en, fr).to_owned();
    match step {
        Step::Written { verified: true } => (
            lang.pick("Drive ready", "Clé prête"),
            fixed("Written and verified.", "Écrite et relue."),
        ),
        Step::Written { verified: false } => (
            lang.pick("Drive ready", "Clé prête"),
            fixed("Written, not verified.", "Écrite, sans relecture."),
        ),
        Step::Burned { verified: true } => (
            lang.pick("Disc ready", "Disque prêt"),
            fixed("Burned and read back.", "Gravé et relu."),
        ),
        Step::Burned { verified: false } => (
            lang.pick("Disc ready", "Disque prêt"),
            fixed("Burned, not read back.", "Gravé, sans relecture."),
        ),
        Step::Downloaded { path } => (
            lang.pick("Image downloaded", "Image téléchargée"),
            path.clone(),
        ),
        Step::Verified => (
            lang.pick("Verification passed", "Vérification réussie"),
            fixed(
                "The drive is identical to the image.",
                "La clé est identique à l'image.",
            ),
        ),
        Step::Saved { path } => (
            lang.pick("Backup done", "Sauvegarde terminée"),
            path.clone(),
        ),
        Step::VaultReady => (
            lang.pick("Vault ready", "Coffre prêt"),
            fixed(
                "It can receive ISO images.",
                "Il peut recevoir des images ISO.",
            ),
        ),
        Step::VaultAdded { name } => (
            lang.pick("Added to the vault", "Ajoutée au coffre"),
            name.clone(),
        ),
        Step::Progress { .. } | Step::Failed { .. } | Step::Cancelled => ("", String::new()),
    }
}

#[must_use]
pub const fn counts_bytes(phase: Phase, done: u64, total: Option<u64>) -> bool {
    total.is_some() || (done > 0 && !matches!(phase, Phase::Erase | Phase::Insert))
}

#[must_use]
pub fn step_label(lang: Lang, phase: Phase) -> &'static str {
    match phase {
        Phase::Download => lang.pick("Download", "Téléchargement"),
        Phase::Source => lang.pick("Checking the image", "Contrôle de l'image"),
        Phase::Authorize => lang.pick(
            "Waiting for the system's authorization",
            "En attente de l'autorisation du système",
        ),
        Phase::Erase => lang.pick("Erasing the disc", "Effacement du disque"),
        Phase::Write => lang.pick("Writing", "Écriture"),
        Phase::Flush => lang.pick("Flushing buffers", "Vidage des tampons"),
        Phase::Close => lang.pick("Closing the disc", "Fermeture du disque"),
        Phase::Verify => lang.pick("Verifying", "Vérification"),
        Phase::Read => lang.pick("Reading the drive", "Lecture du disque"),
        Phase::Insert => lang.pick(
            "Insert the next blank disc",
            "Insérez le disque vierge suivant",
        ),
    }
}

fn first_line(message: &str) -> String {
    let line = message.lines().next().unwrap_or_default();
    match line.char_indices().nth(160) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_gives_the_step_and_percentage() {
        let step = Step::Progress {
            phase: Phase::Write,
            done: 512,
            total: Some(2048),
        };
        let notice = notice(&step, Lang::Fr);
        assert_eq!(notice.title, "Écriture");
        assert_eq!(notice.percent, Some(25));
        assert!(notice.body.starts_with("25 % · "), "{}", notice.body);
        assert!(!notice.last);
    }

    #[test]
    fn without_a_known_size_only_bytes_show() {
        let step = Step::Progress {
            phase: Phase::Download,
            done: 0,
            total: None,
        };
        let notice = notice(&step, Lang::En);
        assert_eq!((notice.title.as_str(), notice.percent), ("Download", None));
    }

    #[test]
    fn a_step_that_counts_nothing_yet_shows_no_byte_count() {
        for phase in [Phase::Insert, Phase::Erase, Phase::Write, Phase::Download] {
            let step = Step::Progress {
                phase,
                done: 0,
                total: None,
            };
            let notice = notice(&step, Lang::En);
            assert_eq!(notice.title, step_label(Lang::En, phase));
            assert_eq!(notice.body, "");
            assert_eq!(notice.body_or_title(), notice.title);
            assert!(!notice.last);
        }
    }

    #[test]
    fn end_failure_and_cancel_are_last() {
        for step in [
            Step::Written { verified: true },
            Step::Burned { verified: true },
            Step::Downloaded {
                path: "Download/a.iso".to_owned(),
            },
            Step::Verified,
            Step::Saved {
                path: "key.img".to_owned(),
            },
            Step::VaultReady,
            Step::VaultAdded {
                name: "a.iso".to_owned(),
            },
            Step::Failed {
                message: "E3005\nsuite".to_owned(),
            },
            Step::Cancelled,
        ] {
            assert!(notice(&step, Lang::Fr).last, "{step:?}");
        }
        let failed = notice(
            &Step::Failed {
                message: "E3005\nsuite".to_owned(),
            },
            Lang::Fr,
        );
        assert_eq!(failed.body, "E3005");
        assert_eq!(failed.body_or_title(), "E3005");
    }

    #[test]
    fn long_message_is_cut() {
        let failed = notice(
            &Step::Failed {
                message: "é".repeat(400),
            },
            Lang::En,
        );
        assert_eq!(failed.body.chars().count(), 161);
    }
}
