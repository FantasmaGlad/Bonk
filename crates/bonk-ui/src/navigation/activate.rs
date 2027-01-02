// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::browse::BrowseMessage;
use crate::burn::BurnMessage;
use crate::catalog::CatalogState;
use crate::library::LibraryMessage;
use crate::model::{Effects, Focus, Message, Model, WriteState};
use crate::proxy::ProxyMessage;
use crate::settings::SettingsMessage;
use crate::stop::Job;
use crate::vault::VaultButton;

impl Model {
    pub(super) fn erases(&self) -> bool {
        match &self.focus {
            Some(Focus::Action) => matches!(self.write, WriteState::Draft { .. }),
            Some(
                Focus::Vault(VaultButton::Confirm)
                | Focus::EraseInternal
                | Focus::CancelAndClose
                | Focus::KeptRemove(_),
            ) => true,
            _ => false,
        }
    }

    pub fn activate(&mut self) -> Effects {
        let message = self.focus.clone().and_then(|focus| match focus {
            Focus::Action => self.action_activation(),
            Focus::Menu => self.menu_activation(),
            Focus::Disk(id) => Some(Message::Select(id)),
            Focus::Details => Some(Message::ToggleDetails),
            Focus::Copy => Some(Message::Copy),
            Focus::Advanced => Some(Message::ToggleAdvanced),
            Focus::Browse => Some(Message::BrowseImage),
            Focus::Tor if self.tor.is_some() => Some(Message::ToggleTor(!self.use_tor)),
            Focus::Tor => Some(Message::OpenTorProject),
            Focus::Vault(button) => Some(Message::Vault(button.message())),
            Focus::GiveUp => Some(Message::CloseInternal),
            Focus::EraseInternal => Some(Message::ConfirmInternal),
            Focus::KeepGoing => Some(Message::KeepGoing),
            Focus::CancelAndClose => Some(Message::CancelAndClose),
            focus => self
                .option_activation(&focus)
                .or_else(|| self.screen_activation(&focus))
                .or_else(|| self.settings_activation(focus)),
        });
        message.map_or_else(Vec::new, |message| self.apply(message))
    }

    fn action_activation(&self) -> Option<Message> {
        match self.write {
            WriteState::Draft { .. } => Some(Message::StartWrite),
            WriteState::Running { .. } => self.may_stop(Job::Write).then_some(Message::CancelWrite),
            WriteState::Finished { .. } => Some(Message::DismissWrite),
            WriteState::Idle => None,
        }
    }

    fn screen_activation(&self, focus: &Focus) -> Option<Message> {
        Some(match focus {
            Focus::Settings => Message::Settings(SettingsMessage::Open),
            Focus::CloseSettings => Message::Settings(SettingsMessage::Close),
            Focus::Library => Message::Library(LibraryMessage::Open),
            Focus::CloseLibrary => Message::Library(LibraryMessage::Close),
            Focus::KeptWrite(sha256) => Message::Library(LibraryMessage::Write(sha256.clone())),
            Focus::KeptRemove(sha256) => Message::Library(LibraryMessage::Remove(sha256.clone())),
            Focus::Catalog => Message::Browse(BrowseMessage::Open),
            Focus::CloseCatalog => Message::Browse(BrowseMessage::Close),
            Focus::System(name) => Message::Browse(BrowseMessage::OpenSystem(name.clone())),
            Focus::CloseSystem => Message::Browse(BrowseMessage::CloseSystem),
            Focus::Variant(id) => Message::Browse(BrowseMessage::Write(id.clone())),
            Focus::Anyway(id) => Message::Browse(BrowseMessage::WriteAnyway(id.clone())),
            Focus::Download(id) => Message::Browse(BrowseMessage::Download(id.clone())),
            Focus::DownloadAction => Message::Browse(self.download_activation()),
            _ => return None,
        })
    }

    fn option_activation(&self, focus: &Focus) -> Option<Message> {
        let WriteState::Draft { raw, mbr, .. } = &self.write else {
            return None;
        };
        match focus {
            Focus::Raw => Some(Message::ToggleRaw(!raw)),
            Focus::Mbr => Some(Message::ToggleMbr(!mbr)),
            Focus::Erase => Some(Message::Burn(BurnMessage::ToggleErase(!self.burn.erase))),
            Focus::Test => Some(Message::Burn(BurnMessage::ToggleTest(!self.burn.test))),
            Focus::Verify => Some(Message::Burn(BurnMessage::ToggleVerify(!self.burn.verify))),
            _ => None,
        }
    }

    fn download_activation(&self) -> BrowseMessage {
        let running = self
            .browse
            .download
            .as_ref()
            .is_some_and(crate::browse::DownloadState::running);
        if running {
            BrowseMessage::CancelDownload
        } else {
            BrowseMessage::DismissDownload
        }
    }

    fn menu_activation(&self) -> Option<Message> {
        match (&self.catalog, self.menu_open) {
            (CatalogState::Ready(systems), true) => {
                let writable = self.menu_choices(systems);
                let choice = (*writable.get(self.menu_index)?).clone();
                Some(Message::MenuChose(Box::new(choice)))
            }
            (CatalogState::Ready(_), false) => Some(Message::ToggleMenu),
            _ => None,
        }
    }

    fn settings_activation(&self, focus: Focus) -> Option<Message> {
        Some(match focus {
            Focus::LanguageMenu => Message::Settings(SettingsMessage::ToggleLanguages),
            Focus::Language(choice) => Message::Settings(SettingsMessage::Language(choice)),
            Focus::Theme(choice) => Message::Settings(SettingsMessage::Theme(choice)),
            Focus::Internal => Message::ToggleInternal(!self.show_internal),
            Focus::Virtual => Message::ToggleVirtual(!self.allow_virtual),
            Focus::All => Message::ToggleAll(!self.show_all),
            Focus::Offline => Message::Settings(SettingsMessage::Offline(!self.offline)),
            Focus::IncognitoAtStart => {
                Message::Settings(SettingsMessage::IncognitoAtStart(!self.incognito_at_start))
            }
            Focus::ProxyTest => Message::Proxy(ProxyMessage::Test),
            Focus::ProxySave => Message::Proxy(ProxyMessage::Save),
            Focus::ProxyPause => Message::Proxy(ProxyMessage::TogglePause),
            Focus::ProxyKeep => Message::Proxy(ProxyMessage::CancelRemove),
            Focus::ProxyRemove if self.proxy.confirm_remove => {
                Message::Proxy(ProxyMessage::ConfirmRemove)
            }
            Focus::ProxyRemove => Message::Proxy(ProxyMessage::Remove),
            Focus::Notify => Message::Settings(SettingsMessage::Notify(!self.notify)),
            Focus::Privacy => Message::Settings(SettingsMessage::Privacy),
            _ => return None,
        })
    }
}
