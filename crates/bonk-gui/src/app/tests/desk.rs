// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::collections::VecDeque;

use bonk_ui::vault::VaultButton;
use iced::event::Status;
use iced::keyboard::Modifiers;
use iced::{Color, Event, Point, Rectangle, mouse};
use iced_test::Selector;
use iced_test::core::widget::operation::{self, Operation, Outcome};
use iced_test::core::{clipboard, renderer, renderer::Headless};
use iced_test::runtime::user_interface::Cache;
use iced_test::selector::{Candidate, Target, is_focused};
use iced_test::simulator::{self, press_key};

use super::fields::{Window, carry_out, headless};
use super::*;
use crate::app::reveal::FOCUSED;
use crate::theme::colors;

pub(super) struct Desk {
    pub(super) app: App,
    pub(super) size: Size,
    renderer: iced::Renderer,
    cache: Cache,
}

fn asks_the_system(app: &App, message: &Message) -> bool {
    let acts = matches!(message, Message::Nav(Nav::Activate));
    acts && matches!(
        app.focus,
        Some(
            Focus::Vault(VaultButton::Add)
                | Focus::Browse
                | Focus::Tor
                | Focus::Privacy
                | Focus::Theme(_)
                | Focus::Language(_)
        )
    )
}

impl Desk {
    pub(super) fn new(app: App, size: Size) -> Self {
        let mut desk = Self {
            app,
            size,
            renderer: headless(),
            cache: Cache::default(),
        };
        desk.hover(Point::new(1.0, 1.0));
        desk
    }

    fn with_ui<T>(&mut self, work: impl FnOnce(&mut Window<'_>, &mut iced::Renderer) -> T) -> T {
        let cache = std::mem::take(&mut self.cache);
        let view = self.app.view();
        let mut ui = Window::build(view, self.size, cache, &mut self.renderer);
        let done = work(&mut ui, &mut self.renderer);
        self.cache = ui.into_cache();
        done
    }

    fn feel(&mut self, event: Event, cursor: mouse::Cursor) -> Status {
        let mut messages = Vec::new();
        let status = self.with_ui(|ui, renderer| {
            let events = [event.clone()];
            let mut clipboard = clipboard::Null;
            ui.update(&events, cursor, renderer, &mut clipboard, &mut messages)
                .1[0]
        });
        messages.extend(heard(&event, status));
        for message in messages {
            self.send(message);
        }
        status
    }

    pub(super) fn send(&mut self, message: Message) {
        let mut waiting = VecDeque::from([message]);
        while let Some(message) = waiting.pop_front() {
            assert!(!asks_the_system(&self.app, &message), "{message:?}");
            let task = self.app.update(message);
            waiting.extend(self.with_ui(|ui, renderer| carry_out(task, ui, renderer)));
        }
    }

    pub(super) fn key(&mut self, key: Named) -> Status {
        self.feel(press_key(key, None), mouse::Cursor::Unavailable)
    }

    pub(super) fn keys(&mut self, keys: &[Named]) {
        for key in keys {
            let _ = self.key(*key);
        }
    }

    pub(super) fn back(&mut self) {
        let mut event = press_key(Named::Tab, None);
        if let Event::Keyboard(keyboard::Event::KeyPressed { modifiers, .. }) = &mut event {
            *modifiers = Modifiers::SHIFT;
        }
        let _ = self.feel(event, mouse::Cursor::Unavailable);
    }

    pub(super) fn type_in(&mut self, letter: &'static str) -> Status {
        let event = press_key(Key::Character(letter.into()), Some(letter.into()));
        self.feel(event, mouse::Cursor::Unavailable)
    }

    pub(super) fn hover(&mut self, at: Point) {
        let moved = Event::Mouse(mouse::Event::CursorMoved { position: at });
        let _ = self.feel(moved, mouse::Cursor::Available(at));
    }

    pub(super) fn click(&mut self, at: Point) {
        for event in simulator::click() {
            let _ = self.feel(event, mouse::Cursor::Available(at));
        }
    }

    pub(super) fn answer(&mut self, at: Point) -> Vec<Message> {
        let mut messages = Vec::new();
        self.with_ui(|ui, renderer| {
            for event in simulator::click() {
                let cursor = mouse::Cursor::Available(at);
                let _ = ui.update(
                    &[event],
                    cursor,
                    renderer,
                    &mut clipboard::Null,
                    &mut messages,
                );
            }
        });
        messages
    }

    pub(super) fn picture(&mut self) -> Vec<Color> {
        let size = Size::new(self.size.width as u32, self.size.height as u32);
        let drawn = self.with_ui(|ui, renderer| {
            let style = renderer::Style {
                text_color: colors().ink,
            };
            let away = mouse::Cursor::Unavailable;
            ui.draw(renderer, &crate::theme::bonk(), &style, away);
            renderer.screenshot(size, 1.0, colors().paper)
        });
        let pixel = |rgba: &[u8; 4]| Color::from_rgb8(rgba[0], rgba[1], rgba[2]);
        drawn.as_chunks().0.iter().map(pixel).collect()
    }

    pub(super) fn wheel(&mut self, by: f32, at: Point) {
        let delta = mouse::ScrollDelta::Pixels { x: 0.0, y: -by };
        let scrolled = Event::Mouse(mouse::Event::WheelScrolled { delta });
        let _ = self.feel(scrolled, mouse::Cursor::Available(at));
    }

    pub(super) fn find<S>(&mut self, selector: S) -> Option<S::Output>
    where
        S: Selector + Send,
        S::Output: Clone + Send,
    {
        let mut find = selector.find();
        self.with_ui(|ui, renderer| ui.operate(renderer, &mut operation::black_box(&mut find)));
        match find.finish() {
            Outcome::Some(found) => found,
            _ => None,
        }
    }

    pub(super) fn stop(&mut self) -> Option<Target> {
        self.find(iced_test::selector::id(FOCUSED))
    }

    pub(super) fn typing(&mut self) -> bool {
        self.find(is_focused()).is_some()
    }

    pub(super) fn place(&mut self, label: &str) -> Option<Rectangle> {
        self.find(label)?.visible_bounds()
    }

    pub(super) fn offset(&mut self) -> f32 {
        let found = self.find(|candidate: Candidate<'_>| match candidate {
            Candidate::Scrollable { translation, .. } => Some(translation.y),
            _ => None,
        });
        found.unwrap_or(f32::NAN)
    }

    pub(super) fn all<T: Clone + Send>(
        &mut self,
        chosen: impl FnMut(Candidate<'_>) -> Option<T> + Send,
    ) -> Vec<T> {
        let mut find = chosen.find_all();
        self.with_ui(|ui, renderer| ui.operate(renderer, &mut operation::black_box(&mut find)));
        match find.finish() {
            Outcome::Some(found) => found,
            _ => Vec::new(),
        }
    }
}
