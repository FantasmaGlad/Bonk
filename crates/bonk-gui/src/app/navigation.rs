// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::advanced::widget::Id;
use iced::event::Status;
use iced::keyboard::{self, Key, key::Named};
use iced::widget::selector::{Target, find, is_focused};
use iced::widget::{operation, scrollable::RelativeOffset};
use iced::{Event, Task, mouse, touch, window};

use super::reveal::{FOCUSED, show};
use super::{App, Effect, Focus, Message, Nav};

pub(super) const LIST: &str = "disks";
pub(super) const PAGE: &str = "page";
pub(super) const SIDE: &str = "side";
pub(super) const SCREEN: &str = "screen";
pub(super) const NO_FIELD: &str = "no-field";

pub(super) struct Before {
    focus: Option<Focus>,
    standing: [bool; 4],
    key: Option<Nav>,
    submitted: bool,
    pointed: bool,
}

impl Before {
    pub(super) fn of(app: &App, message: &Message) -> Self {
        Self {
            focus: app.focus.clone(),
            standing: app.standing(),
            key: match message {
                Message::Nav(nav) => Some(*nav),
                _ => None,
            },
            submitted: matches!(message, Message::ImageSubmitted),
            pointed: matches!(message, Message::Pointer),
        }
    }
}

impl App {
    pub(super) fn follow(&self, before: &Before, effects: &[Effect]) -> Task<Message> {
        let moved = before.focus != self.focus;
        let shown = self.focus_shown && (before.key.is_some() || moved);
        let arrived = (before.standing.iter().zip(self.standing())).any(|(was, is)| is && !was);
        let marked = effects.contains(&Effect::ShowMarked);
        let scroll = if marked {
            Task::none()
        } else if shown && self.focus.is_some() {
            self.reveal(FOCUSED)
        } else if arrived {
            operation::snap_to(PAGE, RelativeOffset::START)
        } else {
            Task::none()
        };
        Task::batch([scroll, self.follow_the_field(before, moved)])
    }

    pub(super) fn reveal(&self, target: &'static str) -> Task<Message> {
        self.erase.disturb();
        self.erase_vault.disturb();
        show(target)
    }

    fn follow_the_field(&self, before: &Before, moved: bool) -> Task<Message> {
        if before.pointed {
            return find(is_focused()).and_then(entered);
        }
        let field = self.focus.as_ref().and_then(Focus::field);
        let called = before.key.is_some() && moved || before.key == Some(Nav::Activate);
        match field {
            Some(field) if called => operation::focus(field),
            _ if before.submitted
                || leaves_the_field(before.focus.as_ref(), self.focus.as_ref()) =>
            {
                operation::focus(NO_FIELD)
            }
            _ => Task::none(),
        }
    }
}

fn entered(target: Target) -> Task<Message> {
    let Target::Focusable { id: Some(id), .. } = target else {
        return Task::none();
    };
    Focus::FIELDS
        .into_iter()
        .find(|(_, name)| id == Id::new(name))
        .map_or_else(Task::none, |(field, _)| {
            Task::done(Message::FieldEntered(field))
        })
}

pub(super) fn leaves_the_field(before: Option<&Focus>, after: Option<&Focus>) -> bool {
    before != after && after.is_some_and(|focus| !focus.is_field())
}

pub(super) fn heard(event: &Event, status: Status) -> Option<Message> {
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat,
            ..
        }) if status == Status::Ignored => map_key(key, *modifiers, *repeat),
        Event::Mouse(mouse::Event::ButtonPressed(_))
        | Event::Touch(touch::Event::FingerPressed { .. }) => Some(Message::Pointer),
        Event::Window(window::Event::FileDropped(path)) => {
            Some(Message::ImagePicked(Some(path.clone())))
        }
        _ => None,
    }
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
