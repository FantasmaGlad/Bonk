// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ops::job::DriveInfo;

use crate::command::equivalent_commands;
use crate::model::{Effects, Focus, Model, WriteState};

mod choice;
mod command;
mod done;
#[cfg(test)]
mod done_tests;
#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod tests;
pub mod text;

pub use choice::{Choice, Entry, Fault, Refusal};
pub use command::{BurnView, burn_args, equivalent_command};
pub use done::{Burned, burned, message};

#[derive(Debug, Clone)]
pub enum BurnMessage {
    Drives(Result<Vec<DriveInfo>, String>),
    ToggleErase(bool),
    ToggleTest(bool),
    Speed(String),
    Copies(String),
    ToggleVerify(bool),
}

#[derive(Debug)]
pub struct BurnState {
    pub drives: Vec<DriveInfo>,
    pub erase: bool,
    pub test: bool,
    pub speed: String,
    pub copies: String,
    pub verify: bool,
}

impl Default for BurnState {
    fn default() -> Self {
        Self {
            drives: Vec::new(),
            erase: false,
            test: false,
            speed: String::new(),
            copies: String::new(),
            verify: true,
        }
    }
}

impl BurnState {
    pub(crate) fn reset_options(&mut self) {
        *self = Self {
            drives: std::mem::take(&mut self.drives),
            ..Self::default()
        };
    }
}

impl Model {
    pub(crate) fn apply_burn(&mut self, message: BurnMessage) -> Effects {
        match message {
            BurnMessage::Drives(Ok(drives)) => return self.on_drives_loaded(drives),
            BurnMessage::Drives(Err(error)) => {
                log::warn!(target: "bonk::gui", reason = error.as_str(); "optical drives not listed");
                return self.on_drives_loaded(Vec::new());
            }
            BurnMessage::ToggleErase(on) => {
                self.focus = Some(Focus::Erase);
                self.burn.erase = on;
            }
            BurnMessage::ToggleTest(on) => {
                self.focus = Some(Focus::Test);
                self.burn.test = on;
            }
            BurnMessage::Speed(typed) => {
                self.focus = Some(Focus::Speed);
                self.burn.speed = typed;
            }
            BurnMessage::Copies(typed) => {
                self.focus = Some(Focus::Copies);
                self.burn.copies = typed;
            }
            BurnMessage::ToggleVerify(on) => {
                self.focus = Some(Focus::Verify);
                self.burn.verify = on;
            }
        }
        Vec::new()
    }

    fn on_drives_loaded(&mut self, drives: Vec<DriveInfo>) -> Effects {
        let swapped = self.selected_disc_differs(&drives);
        self.burn.drives = drives;
        self.drop_lost_selection();
        if swapped {
            self.restart_choice();
        }
        self.sync_write();
        self.fix_focus();
        self.load_menu()
    }

    fn selected_disc_differs(&self, drives: &[DriveInfo]) -> bool {
        let before = self.selected.as_deref().and_then(|id| self.drive(id));
        before.is_some_and(|before| {
            let after = drives.iter().find(|drive| drive.id == before.id);
            after.is_some_and(|after| after.disc != before.disc)
        })
    }

    #[must_use]
    pub fn drives(&self) -> Vec<&DriveInfo> {
        self.burn
            .drives
            .iter()
            .filter(|drive| self.show_all || !drive.records.is_empty())
            .collect()
    }

    #[must_use]
    pub fn drive(&self, id: &str) -> Option<&DriveInfo> {
        self.burn.drives.iter().find(|drive| drive.id == id)
    }

    #[must_use]
    pub fn burns(&self, id: &str) -> bool {
        self.drive(id)
            .is_some_and(|drive| !drive.records.is_empty())
    }

    pub(crate) fn burn_view<'a>(&'a self, image: &'a str, hash: &'a str) -> Option<BurnView<'a>> {
        let choice = self.burn.choice().ok()?;
        let image = image.trim();
        let catalog_id = self.catalog.image_id(image, hash);
        Some(BurnView {
            image,
            hash,
            catalog_id,
            erase: choice.options.erase,
            test: choice.options.test,
            speed: choice.options.speed,
            copies: choice.copies,
            verify: choice.verify,
            anyway: self.anyway_for(catalog_id),
        })
    }

    #[must_use]
    pub fn burn_refusal(&self, image: &str, hash: &str) -> Option<String> {
        if let Some(refusal) = self.source_refusal(image, hash) {
            return Some(refusal.to_owned());
        }
        self.burn
            .refusal(self.draft_disc())
            .map(|refusal| text::refusal(self.lang, refusal))
    }

    fn source_refusal(&self, image: &str, hash: &str) -> Option<&'static str> {
        if self.refuses_address(image) {
            return Some(self.address_refusal());
        }
        let image = image.trim();
        if self.catalog.image_id(image, hash).is_some() {
            None
        } else if image.contains("://") {
            Some(text::address_refusal(self.lang))
        } else if !hash.trim().is_empty() && !bonk_catalog::is_sha256(hash.trim()) {
            Some(text::hash_refusal(self.lang))
        } else {
            None
        }
    }

    fn draft_disc(&self) -> Option<&'static str> {
        self.drive(self.write.disk_id()?)?.disc.as_ref()?.kind
    }

    pub(crate) fn burn_equivalents(&self) -> Option<Vec<String>> {
        let id = self.selected.as_deref()?;
        self.drive(id)?;
        let mut commands = equivalent_commands(self.view_options(), None, None);
        if let WriteState::Draft {
            disk_id,
            image,
            hash,
            ..
        } = &self.write
            && disk_id == id
            && !image.trim().is_empty()
            && let Some(view) = self.burn_view(image, hash)
        {
            commands.push(equivalent_command(id, view));
        }
        Some(commands)
    }
}
