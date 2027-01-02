// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Lang;
use bonk_ops::errors::lookup;

use crate::errors::technical;
use crate::event::Outcome;
use crate::outcome::{done_details, message};
use crate::vault::Left;
use crate::writing::{CANCELLED, Support, Writing};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub title: String,
    pub state: Option<String>,
    pub next: Option<&'static str>,
    pub details: Vec<String>,
}

impl Report {
    #[must_use]
    pub fn of_write(lang: Lang, outcome: &Outcome, writing: &Writing) -> Self {
        match outcome {
            Outcome::Failed { code, .. } => {
                let support = writing.support(code.as_deref(), outcome.killed());
                let state = support.map(|support| state(lang, support, writing.burn).to_owned());
                Self {
                    state,
                    ..Self::failed(lang, outcome)
                }
            }
            _ => Self::done(lang, outcome),
        }
    }

    #[must_use]
    pub fn of_vault(lang: Lang, outcome: &Outcome) -> Self {
        let Outcome::Failed { code, message } = outcome else {
            return Self::done(lang, outcome);
        };
        let code = code.as_deref().filter(|code| *code != CANCELLED);
        Self {
            title: failure_title(lang, outcome),
            state: Some(technical(message)),
            next: None,
            details: code.map(|code| format!("[{code}]")).into_iter().collect(),
        }
    }

    pub(crate) fn of_vault_left(lang: Lang, outcome: &Outcome, left: Left) -> Self {
        Self {
            state: Some(left.line(lang).to_owned()),
            ..Self::failed(lang, outcome)
        }
    }

    #[must_use]
    pub fn of_download(lang: Lang, outcome: &Outcome) -> Self {
        match outcome {
            Outcome::Failed { .. } => Self::failed(lang, outcome),
            _ => Self::done(lang, outcome),
        }
    }

    fn done(lang: Lang, outcome: &Outcome) -> Self {
        let boots = matches!(outcome, Outcome::Done { boots: true, .. });
        Self {
            title: message(lang, outcome),
            state: None,
            next: boots.then(|| {
                lang.pick(
                    "Eject the drive if the system shows it, then unplug it. To use it, start the computer from it: the boot menu often opens with F12, F11, F8 or Esc.",
                    "Éjectez le disque si le système le montre, puis débranchez-le. Pour l'utiliser, démarrez l'ordinateur dessus : le menu de démarrage s'ouvre souvent avec F12, F11, F8 ou Échap.",
                )
            }),
            details: done_details(lang, outcome),
        }
    }

    fn failed(lang: Lang, outcome: &Outcome) -> Self {
        let detail = match outcome {
            Outcome::Failed {
                code: Some(code),
                message,
            } => Some(format!("{} [{code}]", technical(message))),
            Outcome::Failed { message, .. } => Some(technical(message)),
            _ => None,
        };
        Self {
            title: failure_title(lang, outcome),
            state: None,
            next: None,
            details: detail.into_iter().collect(),
        }
    }

    #[must_use]
    pub fn explained(mut self, lang: Lang, outcome: &Outcome) -> Self {
        if let Outcome::Failed {
            code: Some(code), ..
        } = outcome
            && code != CANCELLED
        {
            self.details.push(match lang {
                Lang::En => format!("See \"bonk explain {code}\"."),
                Lang::Fr => format!("Voir « bonk explain {code} »."),
            });
        }
        self
    }

    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let next = self.next.map(str::to_owned);
        [Some(self.title.clone()), self.state.clone(), next]
            .into_iter()
            .flatten()
            .chain(self.details.iter().cloned())
            .collect()
    }
}

fn failure_title(lang: Lang, outcome: &Outcome) -> String {
    let code = match outcome {
        Outcome::Failed { code, .. } => code.as_deref(),
        _ => None,
    };
    if code == Some(CANCELLED) {
        return lang
            .pick("STOPPED at your request.", "ARRÊTÉ à votre demande.")
            .to_owned();
    }
    match (code.and_then(lookup), lang) {
        (Some(entry), Lang::En) => format!("FAILED: {}.", entry.title),
        (Some(entry), Lang::Fr) => format!("ÉCHEC : {}.", entry.title_fr),
        (None, _) => lang.pick("FAILED.", "ÉCHEC.").to_owned(),
    }
}

fn state(lang: Lang, support: Support, burn: bool) -> &'static str {
    match (support, burn) {
        (Support::Unchanged, false) => lang.pick(
            "The drive was not changed.",
            "Le disque n'a pas été modifié.",
        ),
        (Support::Incomplete, false) => lang.pick(
            "The drive is incomplete and will not start. Write it again in full before using it.",
            "Le disque est incomplet et ne démarrera pas. Réécrivez-le en entier avant de l'utiliser.",
        ),
        (Support::Unchecked, false) => lang.pick(
            "The image is written but was not checked.",
            "L'image est écrite, mais n'a pas été contrôlée.",
        ),
        (Support::Different, false) => lang.pick(
            "What was read back differs from the image: do not use this drive. Write it again; after two failures, change the USB port, then the drive.",
            "La relecture diffère de l'image : n'utilisez pas ce disque. Réécrivez-le ; après deux échecs, changez de port USB, puis de disque.",
        ),
        (Support::Unchanged, true) => lang.pick(
            "The disc was not changed.",
            "Le disque n'a pas été modifié.",
        ),
        (Support::Incomplete, true) => lang.pick(
            "The disc is incomplete: do not use it. A write-once disc is lost; a rewritable one can be erased and burned again.",
            "Le disque est incomplet : ne l'utilisez pas. Inscriptible une seule fois, il est perdu ; réinscriptible, il peut être effacé et gravé de nouveau.",
        ),
        (Support::Unreadable, _) => lang.pick(
            "The disc is burned but the drive cannot read it back: do not use it. Burn another one.",
            "Le disque est gravé, mais le graveur ne peut pas le relire : ne l'utilisez pas. Gravez-en un autre.",
        ),
        (Support::Unchecked, true) => lang.pick(
            "The image is burned but was not checked.",
            "L'image est gravée, mais n'a pas été contrôlée.",
        ),
        (Support::Different, true) => lang.pick(
            "What was read back differs from the image: do not use this disc. Burn another one.",
            "La relecture diffère de l'image : n'utilisez pas ce disque. Gravez-en un autre.",
        ),
        (Support::Tested, _) => lang.pick(
            "This was a test burn: nothing was burned on the disc.",
            "C'était une gravure d'essai : rien n'a été gravé sur le disque.",
        ),
    }
}

#[cfg(test)]
mod tests;
