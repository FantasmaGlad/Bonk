// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::browse::BrowseMessage;
use crate::catalog::CatalogState;
use crate::library::LibraryMessage;
use crate::model::{Effect, Effects, Focus, Message, Model, Nav};
use crate::settings::{Screen, SettingsMessage};

mod activate;
mod order;
#[cfg(test)]
mod tests;

impl Model {
    pub fn navigate(&mut self, nav: Nav) -> Effects {
        match nav {
            Nav::Activate if !self.focus_shown && self.erases() => {
                self.focus_shown = true;
                return Vec::new();
            }
            Nav::Activate | Nav::Escape => {}
            Nav::Next | Nav::Previous | Nav::Up | Nav::Down => self.focus_shown = true,
        }
        if let Some(effects) = self.navigate_overlay(nav) {
            return effects;
        }
        let order = self.focus_order();
        let current = self
            .focus
            .as_ref()
            .and_then(|focus| order.iter().position(|item| item == focus));
        match nav {
            Nav::Activate if current.is_some() => return self.activate(),
            Nav::Escape => {
                if let Some(id) = self.selected.clone() {
                    return self.apply(Message::Select(id));
                }
                self.focus = None;
            }
            _ => {
                if let Some(index) = target(&order, current, nav) {
                    self.focus = Some(order[index].clone());
                }
            }
        }
        Vec::new()
    }

    fn navigate_overlay(&mut self, nav: Nav) -> Option<Effects> {
        self.navigate_dialog(nav)
            .or_else(|| self.navigate_languages(nav))
            .or_else(|| self.step_filter(nav))
            .or_else(|| self.leave_screen(nav))
            .or_else(|| self.navigate_menu(nav))
    }

    fn navigate_dialog(&mut self, nav: Nav) -> Option<Effects> {
        if self.closes() {
            return Some(Vec::new());
        }
        let [safe, other] = self.dialog_choices()?;
        let on_the_other = self.focus.as_ref() == Some(&other);
        let acts = matches!(nav, Nav::Activate | Nav::Escape);
        let chosen = match nav {
            Nav::Activate if on_the_other => other,
            Nav::Activate | Nav::Escape => safe,
            _ if self.focus.as_ref() == Some(&safe) => other,
            _ => safe,
        };
        self.focus = Some(chosen);
        Some(if acts { self.activate() } else { Vec::new() })
    }

    fn step_filter(&mut self, nav: Nav) -> Option<Effects> {
        if !matches!(nav, Nav::Up | Nav::Down) {
            return None;
        }
        let CatalogState::Ready(systems) = &self.catalog else {
            return None;
        };
        let message = match &self.focus {
            Some(Focus::MenuFilter(kind)) => {
                let mut lists = self.menu_lists(systems).into_iter();
                let list = lists.find(|list| list.kind == *kind)?;
                list.step(nav).map(|id| kind.message(id))
            }
            Some(Focus::CatalogFilter(kind)) => {
                let mut lists = self.filter_lists(systems).into_iter();
                let list = lists.find(|list| list.kind == *kind)?;
                list.step(nav).map(|id| Message::Browse(kind.message(id)))
            }
            _ => return None,
        };
        Some(message.map_or_else(Vec::new, |message| self.apply(message)))
    }

    fn leave_screen(&mut self, nav: Nav) -> Option<Effects> {
        if nav != Nav::Escape {
            return None;
        }
        let message = match self.screen {
            Screen::Main => return None,
            Screen::Settings => Message::Settings(SettingsMessage::Close),
            Screen::Library => Message::Library(LibraryMessage::Close),
            Screen::Catalog if self.browse.opened.is_some() => {
                Message::Browse(BrowseMessage::CloseSystem)
            }
            Screen::Catalog => Message::Browse(BrowseMessage::Close),
        };
        Some(self.apply(message))
    }

    fn navigate_menu(&mut self, nav: Nav) -> Option<Effects> {
        if !self.menu_open || self.screen != Screen::Main || !self.draft_shown() {
            return None;
        }
        match nav {
            Nav::Up | Nav::Down => Some(self.move_in_menu(nav)),
            Nav::Escape => {
                self.menu_open = false;
                self.focus = Some(Focus::Menu);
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
        vec![Effect::ShowMarked]
    }
}

fn target(order: &[Focus], current: Option<usize>, nav: Nav) -> Option<usize> {
    let last = order.len().checked_sub(1)?;
    let is_disk = |at: &usize| matches!(order[*at], Focus::Disk(_));
    match (nav, current) {
        (Nav::Next, Some(at)) if at < last => Some(at + 1),
        (Nav::Next, _) => Some(0),
        (Nav::Previous, Some(at)) if at > 0 => Some(at - 1),
        (Nav::Previous, _) => Some(last),
        (Nav::Down, Some(at)) if order[at] != Focus::Copy => {
            (at + 1..order.len()).find(is_disk).or(Some(at))
        }
        (Nav::Down, _) => (0..order.len()).find(is_disk),
        (Nav::Up, Some(at)) => (0..at).rev().find(is_disk),
        _ => None,
    }
}
