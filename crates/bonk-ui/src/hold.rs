// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Lang;

use crate::model::{Model, WRITE_DELAY, WriteState};
use crate::text::options_button;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hold {
    Hidden,
    Vault,
    Download,
    Address(&'static str),
    Hash { shown: bool },
    Burn(String),
    Image,
    Delay,
    Writing,
    Reading,
    OtherDownload,
}

impl Hold {
    #[must_use]
    pub fn line(&self, lang: Lang) -> Option<String> {
        let line = match self {
            Self::Hidden | Self::Image | Self::Delay => return None,
            Self::Vault => lang.pick(
                "A vault action is running: writing waits for it to end.",
                "Une action sur le coffre est en cours : l'écriture attend sa fin.",
            ),
            Self::Download => lang.pick(
                "An image is downloading: writing waits for it to end.",
                "Une image se télécharge : l'écriture attend sa fin.",
            ),
            Self::Address(reason) => reason,
            Self::Hash { shown: false } => return Some(hidden_hash(lang)),
            Self::Hash { shown: true } => lang.pick(
                "A web address needs its SHA-256 hash, in the field above.",
                "Une adresse web demande son empreinte SHA-256, dans le champ au-dessus.",
            ),
            Self::Burn(reason) => reason,
            Self::Writing => lang.pick(
                "A drive is being written: the download waits for it to end.",
                "Une écriture est en cours : le téléchargement attend sa fin.",
            ),
            Self::Reading => lang.pick(
                "A vault is being read: the download waits for it to end.",
                "Un coffre est en cours de lecture : le téléchargement attend sa fin.",
            ),
            Self::OtherDownload => lang.pick(
                "An image is downloading: the next one waits for it to end.",
                "Une image se télécharge : la suivante attend sa fin.",
            ),
        };
        Some(line.to_owned())
    }
}

fn hidden_hash(lang: Lang) -> String {
    let button = options_button(lang, false);
    match lang {
        Lang::En => {
            format!("A web address needs its SHA-256 hash, in the field behind \"{button}\".")
        }
        Lang::Fr => format!(
            "Une adresse web demande son empreinte SHA-256, dans le champ derrière « {button} »."
        ),
    }
}

#[must_use]
pub fn is_web_address(text: &str) -> bool {
    let text = text.trim().to_ascii_lowercase();
    ["http://", "https://", "ftp://"]
        .iter()
        .any(|scheme| text.starts_with(scheme))
}

impl Model {
    #[must_use]
    pub fn write_hold(&self) -> Option<Hold> {
        let WriteState::Draft {
            disk_id,
            image,
            hash,
            chosen,
            ..
        } = &self.write
        else {
            return Some(Hold::Hidden);
        };
        if !self.draft_shown() || self.selected.as_ref() != Some(disk_id) {
            return Some(Hold::Hidden);
        }
        let held = self
            .vault_hold()
            .or_else(|| self.source_hold(disk_id, image, hash));
        if held.is_some() {
            held
        } else if image.trim().is_empty() {
            Some(Hold::Image)
        } else {
            (chosen.elapsed() < WRITE_DELAY).then_some(Hold::Delay)
        }
    }

    fn source_hold(&self, disk_id: &str, image: &str, hash: &str) -> Option<Hold> {
        if self.burns(disk_id) {
            self.burn_refusal(image, hash).map(Hold::Burn)
        } else if self.refuses_draft() {
            Some(Hold::Address(self.address_refusal()))
        } else {
            (is_web_address(image) && hash.trim().is_empty()).then_some(Hold::Hash {
                shown: self.advanced,
            })
        }
    }

    #[must_use]
    pub fn write_ready(&self) -> bool {
        self.write_hold().is_none()
    }

    #[must_use]
    pub fn write_refusal(&self) -> Option<String> {
        self.write_hold()?.line(self.lang)
    }

    #[must_use]
    pub fn download_hold(&self) -> Option<Hold> {
        let writing = matches!(self.write, WriteState::Running { .. }) || self.vault.is_busy();
        if self.closes() {
            Some(Hold::Hidden)
        } else if self.one_task && self.vault.reads() {
            Some(Hold::Reading)
        } else if self.one_task && writing {
            Some(Hold::Writing)
        } else if self.downloading() {
            Some(Hold::OtherDownload)
        } else {
            self.network_closed()
                .then(|| Hold::Address(self.closed_reason()))
        }
    }

    #[must_use]
    pub fn download_refusal(&self) -> Option<String> {
        self.download_hold()?.line(self.lang)
    }
}

#[cfg(test)]
mod tests;
