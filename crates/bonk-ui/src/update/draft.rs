// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::model::{Effect, Effects, Focus, Message, Model, WriteState};
use crate::source::ImageSource;

impl Model {
    pub(super) fn apply_draft(&mut self, message: Message) -> Effects {
        let focus = match &message {
            Message::ImageInput(_) => Focus::Image,
            Message::HashInput(_) => Focus::Hash,
            Message::ToggleRaw(_) => Focus::Raw,
            Message::ToggleMbr(_) => Focus::Mbr,
            Message::BrowseImage => Focus::Browse,
            Message::ToggleAdvanced => Focus::Advanced,
            Message::ImagePicked(path) => {
                return self.on_file_chosen(path.clone().map(ImageSource::File));
            }
            Message::DeviceFile { path, name } => {
                let (path, name) = (path.clone(), name.clone());
                return self.on_file_chosen(Some(ImageSource::Device { path, name }));
            }
            Message::ImageSubmitted => {
                self.restart_delay();
                Focus::Action
            }
            _ => return Vec::new(),
        };
        self.focus = Some(focus);
        match (message, &mut self.write) {
            (Message::ImageInput(text), draft @ WriteState::Draft { .. }) => {
                draft.set_image(text);
                self.requested = None;
            }
            (Message::HashInput(text), WriteState::Draft { hash, .. }) => *hash = text,
            (Message::ToggleRaw(on), WriteState::Draft { raw, .. }) => *raw = on,
            (Message::ToggleMbr(on), WriteState::Draft { mbr, .. }) => *mbr = on,
            (Message::BrowseImage, _) => return vec![Effect::PickImage],
            (Message::ToggleAdvanced, _) => self.advanced = !self.advanced,
            _ => {}
        }
        Vec::new()
    }

    fn on_file_chosen(&mut self, source: Option<ImageSource>) -> Effects {
        if let Some(source) = source
            && matches!(self.write, WriteState::Draft { .. })
        {
            self.fill_draft(&source);
            self.requested = None;
        }
        Vec::new()
    }
}
