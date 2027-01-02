// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Layout, Shell, layout, mouse, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, touch};

use super::Message;

pub(crate) const STILL: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub(crate) struct Place(Cell<Option<(Point, Option<Instant>)>>);

impl Place {
    fn is_still(&self, at: Point) -> bool {
        match self.0.get() {
            Some((known, moved)) if known == at => {
                moved.is_none_or(|moved| moved.elapsed() >= STILL)
            }
            known => {
                self.0.set(Some((at, known.map(|_| Instant::now()))));
                known.is_none()
            }
        }
    }

    pub(crate) fn disturb(&self) {
        let known = self.0.get();
        self.0.set(known.map(|(at, _)| (at, Some(Instant::now()))));
    }

    #[cfg(test)]
    pub(crate) fn age(&self) {
        let known = self.0.get();
        self.0.set(known.map(|(at, _)| (at, None)));
    }
}

pub(super) struct Steady<'a> {
    content: Element<'a, Message>,
    place: &'a Place,
}

pub(super) fn steady<'a>(
    place: &'a Place,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(Steady {
        content: content.into(),
        place,
    })
}

fn is_press(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
    )
}

impl Widget<Message, Theme, Renderer> for Steady<'_> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let still = self.place.is_still(bounds.position());
        if !still && is_press(event) && cursor.is_over(bounds) {
            shell.capture_event();
            return;
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
}
