use bonk_ops::job::DriveInfo;

use crate::command::equivalent_commands;
use crate::model::{Effects, Focus, Model, WriteState};

mod command;
mod done;
#[cfg(test)]
mod tests;
pub mod text;

pub use command::{BurnView, burn_args, equivalent_command};
pub use done::{Burned, burned, message};

#[derive(Debug, Clone)]
pub enum BurnMessage {
    Drives(Result<Vec<DriveInfo>, String>),
    ToggleErase(bool),
}

#[derive(Debug, Default)]
pub struct BurnState {
    pub drives: Vec<DriveInfo>,
    pub erase: bool,
}

impl Model {
    pub(crate) fn apply_burn(&mut self, message: BurnMessage) -> Effects {
        match message {
            BurnMessage::Drives(Ok(drives)) => self.on_drives_loaded(drives),
            BurnMessage::Drives(Err(error)) => {
                log::warn!(target: "bonk::gui", reason = error.as_str(); "optical drives not listed");
                self.on_drives_loaded(Vec::new())
            }
            BurnMessage::ToggleErase(on) => {
                self.focus = Some(Focus::Erase);
                self.burn.erase = on;
                Vec::new()
            }
        }
    }

    fn on_drives_loaded(&mut self, drives: Vec<DriveInfo>) -> Effects {
        self.burn.drives = drives;
        self.drop_lost_selection();
        self.sync_write();
        self.fix_focus();
        self.load_menu()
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

    pub(crate) fn burn_view<'a>(&'a self, image: &'a str, hash: &'a str) -> BurnView<'a> {
        let image = image.trim();
        let catalog_id = self.catalog.image_id(image, hash);
        BurnView {
            image,
            hash,
            catalog_id,
            erase: self.burn.erase,
            anyway: self.anyway_for(catalog_id),
        }
    }

    #[must_use]
    pub fn burn_refusal(&self, image: &str, hash: &str) -> Option<&'static str> {
        if self.refuses_address(image) {
            return Some(self.address_refusal());
        }
        let view = self.burn_view(image, hash);
        if view.catalog_id.is_some() {
            None
        } else if view.image.contains("://") {
            Some(text::address_refusal(self.lang))
        } else if !hash.trim().is_empty() && !bonk_catalog::is_sha256(hash.trim()) {
            Some(text::hash_refusal(self.lang))
        } else {
            None
        }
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
        {
            commands.push(equivalent_command(id, self.burn_view(image, hash)));
        }
        Some(commands)
    }
}
