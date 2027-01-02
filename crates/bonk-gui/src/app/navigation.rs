// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::keyboard::{self, Key, key::Named};

use super::{Focus, Message, Nav};

pub(super) const LIST: &str = "disks";
pub(super) const PAGE: &str = "page";
pub(super) const NO_FIELD: &str = "no-field";

pub(super) fn leaves_the_field(before: Option<&Focus>, after: Option<&Focus>) -> bool {
    before != after && after.is_some_and(|focus| !focus.is_field())
}

pub(crate) fn map_key(key: &Key, modifiers: keyboard::Modifiers, repeat: bool) -> Option<Message> {
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    let nav = match key {
        Key::Named(Named::Tab) if modifiers.shift() => Nav::Previous,
        Key::Named(Named::Tab) => Nav::Next,
        Key::Named(Named::Space | Named::Enter) if !repeat => Nav::Activate,
        Key::Named(Named::ArrowUp) => Nav::Up,
        Key::Named(Named::ArrowDown) => Nav::Down,
        Key::Named(Named::Escape) => Nav::Escape,
        _ => return None,
    };
    Some(Message::Nav(nav))
}
