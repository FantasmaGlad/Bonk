// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::browse::BrowseMessage;
use crate::burn::BurnMessage;
use crate::catalog::CatalogState;
use crate::closing::Closing;
use crate::library::LibraryMessage;
use crate::model::{Effect, Effects, Focus, Message, Model, Nav, WriteState};
use crate::proxy::ProxyMessage;
use crate::settings::{Screen, SettingsMessage};
use crate::stop::Job;

pub fn is_disk(order: &[Focus], i: usize) -> bool {
    matches!(order.get(i), Some(Focus::Disk(_)))
}

impl Model {
    pub fn focus_order(&self) -> Vec<Focus> {
        match self.closing {
            Closing::No => {}
            Closing::Asked { .. } => return vec![Focus::KeepGoing, Focus::CancelAndClose],
            Closing::Stopping { .. } => return Vec::new(),
        }
        match self.screen {
            Screen::Settings => return self.settings_focus_order(),
            Screen::Library => return self.library_focus_order(),
            Screen::Catalog => return self.catalog_focus_order(),
            Screen::Main => {}
        }
        let mut order = Vec::new();
        if !self.offline {
            order.extend([Focus::Tor, Focus::Catalog]);
        }
        order.extend([Focus::Library, Focus::Settings]);
        if self.error.is_none() {
            for (disk, _) in self.entries() {
                self.card_focus(&disk.id, false, &mut order);
            }
            for drive in self.drives() {
                self.card_focus(&drive.id, true, &mut order);
            }
        }
        if matches!(
            self.write,
            WriteState::Running { .. } | WriteState::Finished { .. }
        ) {
            order.push(Focus::Action);
        }
        order.push(Focus::Copy);
        order
    }

    fn card_focus(&self, id: &str, drive: bool, order: &mut Vec<Focus>) {
        order.push(Focus::Disk(id.to_owned()));
        if self.selected.as_deref() == Some(id) {
            order.push(Focus::Details);
        }
        if self.write.disk_id() != Some(id) || !self.draft_shown() {
            return;
        }
        order.extend([Focus::Menu, Focus::Advanced]);
        if self.advanced {
            order.extend([Focus::Image, Focus::Browse, Focus::Hash]);
            if !drive {
                order.extend([Focus::Raw, Focus::Mbr]);
            }
        }
        if drive {
            order.push(Focus::Erase);
            if self.advanced {
                order.extend([Focus::Test, Focus::Speed, Focus::Copies, Focus::Verify]);
            }
        }
        order.push(Focus::Action);
    }

    pub fn fix_focus(&mut self) {
        if self
            .focus
            .as_ref()
            .is_some_and(|focus| !self.focus_order().contains(focus))
        {
            self.focus = None;
        }
    }

    pub fn navigate(&mut self, nav: Nav) -> Effects {
        if let Some(effects) = self.navigate_overlay(nav) {
            return effects;
        }
        let order = self.focus_order();
        let current = self
            .focus
            .as_ref()
            .and_then(|focus| order.iter().position(|item| item == focus));
        let target = match nav {
            Nav::Activate if current.is_some() => return self.activate(),
            Nav::Activate => None,
            Nav::Escape => {
                if let Some(id) = self.selected.clone() {
                    return self.apply(Message::Select(id));
                }
                self.focus = None;
                None
            }
            Nav::Next | Nav::Previous | Nav::Down | Nav::Up => target(&order, current, nav),
        };
        let Some(index) = target else {
            return Vec::new();
        };
        self.focus = Some(order[index].clone());
        follow(&order, index)
    }

    fn navigate_overlay(&mut self, nav: Nav) -> Option<Effects> {
        if let Some(effects) = self.navigate_closing(nav) {
            return Some(effects);
        }
        if self.confirming_internal {
            return Some(if nav == Nav::Escape {
                self.apply(Message::CloseInternal)
            } else {
                Vec::new()
            });
        }
        if let Some(effects) = self.navigate_languages(nav) {
            return Some(effects);
        }
        match (nav, self.screen) {
            (Nav::Escape, Screen::Settings) => {
                return Some(self.apply(Message::Settings(SettingsMessage::Close)));
            }
            (Nav::Escape, Screen::Library) => {
                return Some(self.apply(Message::Library(LibraryMessage::Close)));
            }
            (Nav::Escape, Screen::Catalog) => {
                let back = if self.browse.opened.is_some() {
                    BrowseMessage::CloseSystem
                } else {
                    BrowseMessage::Close
                };
                return Some(self.apply(Message::Browse(back)));
            }
            _ => {}
        }
        if !self.menu_open {
            return None;
        }
        match nav {
            Nav::Up | Nav::Down => Some(self.move_in_menu(nav)),
            Nav::Escape => {
                self.menu_open = false;
                Some(Vec::new())
            }
            _ => None,
        }
    }

    fn move_in_menu(&mut self, nav: Nav) -> Effects {
        let CatalogState::Ready(systems) = &self.catalog else {
            return Vec::new();
        };
        let count = self.menu_choices(systems).len();
        if count == 0 {
            return Vec::new();
        }
        self.menu_index = match nav {
            Nav::Up => self.menu_index.saturating_sub(1),
            _ => (self.menu_index + 1).min(count - 1),
        };
        vec![Effect::ScrollMenu(
            self.menu_index as f32 / (count.max(2) - 1) as f32,
        )]
    }

    pub fn activate(&mut self) -> Effects {
        let message = match self.focus.clone() {
            Some(Focus::Settings) => Message::Settings(SettingsMessage::Open),
            Some(Focus::CloseSettings) => Message::Settings(SettingsMessage::Close),
            Some(Focus::Library) => Message::Library(LibraryMessage::Open),
            Some(Focus::CloseLibrary) => Message::Library(LibraryMessage::Close),
            Some(Focus::Catalog) => Message::Browse(BrowseMessage::Open),
            Some(Focus::CloseCatalog) => Message::Browse(BrowseMessage::Close),
            Some(Focus::System(name)) => Message::Browse(BrowseMessage::OpenSystem(name)),
            Some(Focus::CloseSystem) => Message::Browse(BrowseMessage::CloseSystem),
            Some(Focus::Variant(id)) => Message::Browse(BrowseMessage::Write(id)),
            Some(Focus::Anyway(id)) => Message::Browse(BrowseMessage::WriteAnyway(id)),
            Some(Focus::Download(id)) => Message::Browse(BrowseMessage::Download(id)),
            Some(Focus::DownloadAction) => Message::Browse(self.download_activation()),
            Some(Focus::CatalogSearch) => return Vec::new(),
            Some(Focus::KeptWrite(sha256)) => Message::Library(LibraryMessage::Write(sha256)),
            Some(Focus::KeptRemove(sha256)) => Message::Library(LibraryMessage::Remove(sha256)),
            Some(Focus::Disk(id)) => Message::Select(id),
            Some(Focus::Details) => Message::ToggleDetails,
            Some(Focus::Copy) => Message::Copy,
            Some(Focus::Advanced) => Message::ToggleAdvanced,
            Some(Focus::Menu) => match self.menu_activation() {
                Some(message) => message,
                None => return Vec::new(),
            },
            Some(Focus::Browse) => Message::BrowseImage,
            Some(Focus::Tor) if self.tor.is_some() => Message::ToggleTor(!self.use_tor),
            Some(Focus::Tor) => Message::OpenTorProject,
            Some(
                focus @ (Focus::Raw | Focus::Mbr | Focus::Erase | Focus::Test | Focus::Verify),
            ) => match self.option_activation(&focus) {
                Some(message) => message,
                None => return Vec::new(),
            },
            Some(Focus::Image | Focus::Hash | Focus::Speed | Focus::Copies) | None => {
                return Vec::new();
            }
            Some(Focus::Action) => match self.write {
                WriteState::Draft { .. } => Message::StartWrite,
                WriteState::Running { .. } if self.may_stop(Job::Write) => Message::CancelWrite,
                WriteState::Finished { .. } => Message::DismissWrite,
                WriteState::Running { .. } | WriteState::Idle => return Vec::new(),
            },
            Some(focus) => match self.settings_activation(focus) {
                Some(message) => message,
                None => return Vec::new(),
            },
        };
        self.apply(message)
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

fn target(order: &[Focus], current: Option<usize>, nav: Nav) -> Option<usize> {
    let last = order.len() - 1;
    match nav {
        Nav::Next => Some(current.map_or(0, |i| if i == last { 0 } else { i + 1 })),
        Nav::Previous => Some(current.map_or(last, |i| if i == 0 { last } else { i - 1 })),
        Nav::Down => match current {
            Some(i)
                if !matches!(
                    order[i],
                    Focus::Tor | Focus::Catalog | Focus::Library | Focus::Settings | Focus::Copy
                ) =>
            {
                (i + 1..order.len())
                    .find(|j| is_disk(order, *j))
                    .or(Some(i))
            }
            _ => order.iter().position(|item| matches!(item, Focus::Disk(_))),
        },
        Nav::Up => match current {
            Some(i) if in_disk_area(&order[i]) => (0..i).rev().find(|j| is_disk(order, *j)),
            _ => None,
        },
        Nav::Activate | Nav::Escape => None,
    }
}

fn in_disk_area(focus: &Focus) -> bool {
    matches!(
        focus,
        Focus::Disk(_)
            | Focus::Details
            | Focus::Menu
            | Focus::Advanced
            | Focus::Image
            | Focus::Browse
            | Focus::Hash
            | Focus::Raw
            | Focus::Mbr
            | Focus::Erase
            | Focus::Test
            | Focus::Speed
            | Focus::Copies
            | Focus::Verify
            | Focus::Action
            | Focus::Copy
    )
}

fn follow(order: &[Focus], index: usize) -> Effects {
    let disk_positions: Vec<usize> = (0..order.len()).filter(|i| is_disk(order, *i)).collect();
    let rank = disk_positions.iter().position(|i| *i == index);
    match rank.filter(|_| disk_positions.len() > 1) {
        Some(rank) => vec![Effect::ScrollList(
            rank as f32 / (disk_positions.len() - 1) as f32,
        )],
        None => Vec::new(),
    }
}
