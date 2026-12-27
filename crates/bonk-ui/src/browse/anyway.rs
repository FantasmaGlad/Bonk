// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_catalog::search::Support;
use bonk_hal::Lang;

use crate::catalog::{CatalogState, Choice, find_id, source_note};
use crate::model::{Model, WriteState};

impl Model {
    #[must_use]
    pub fn admits(&self, choice: &Choice) -> bool {
        let support = self.support();
        choice.goes_to(support)
            || (self.browse.anyway.as_deref() == Some(choice.id.as_str())
                && choice.goes_anyway(support))
    }

    #[must_use]
    pub fn offers_anyway(&self, choice: &Choice) -> bool {
        choice.goes_anyway(self.support())
    }

    pub(crate) fn anyway_for(&self, catalog_id: Option<&str>) -> bool {
        catalog_id.is_some() && catalog_id == self.browse.anyway.as_deref()
    }

    fn anyway_draft(&self) -> Option<&str> {
        let WriteState::Draft { image, hash, .. } = &self.write else {
            return None;
        };
        let id = self.catalog.image_id(image.trim(), hash)?;
        self.anyway_for(Some(id)).then_some(id)
    }

    #[must_use]
    pub fn writes_anyway(&self) -> bool {
        self.anyway_draft().is_some()
    }

    #[must_use]
    pub fn anyway_warning(&self) -> Option<String> {
        let id = self.anyway_draft()?;
        let CatalogState::Ready(systems) = &self.catalog else {
            return None;
        };
        let (_, choice) = find_id(systems, id)?;
        let reason = source_note(choice, self.support(), self.lang)?;
        Some(warning(&reason, self.support(), self.lang))
    }
}

#[must_use]
pub fn anyway_button(support: Option<Support>, lang: Lang) -> &'static str {
    match support {
        Some(Support::Disc { .. }) => lang.pick("Burn anyway", "Graver quand même"),
        _ => lang.pick("Write anyway", "Écrire quand même"),
    }
}

fn warning(reason: &str, support: Option<Support>, lang: Lang) -> String {
    let copy = match support {
        Some(Support::Disc { .. }) => lang.pick(
            "Bonk burns its bytes as a file: the disc may not start.",
            "Bonk grave ses octets comme un fichier : le disque risque de ne pas démarrer.",
        ),
        _ => lang.pick(
            "Bonk writes its bytes as they are: the drive may not start.",
            "Bonk écrit ses octets tels quels : la clé risque de ne pas démarrer.",
        ),
    };
    format!("{reason}. {copy}")
}
