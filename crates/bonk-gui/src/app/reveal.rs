// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::advanced::widget::operation::{self, Scrollable, scrollable::AbsoluteOffset};
use iced::advanced::widget::{Id, Operation, operate};
use iced::widget::selector::{Candidate, Selector};
use iced::{Rectangle, Task, Vector};

pub(super) const FOCUSED: &str = "focused";
pub(super) const MARKED: &str = "marked";
const MARGIN: f32 = 8.0;
const ROUNDING: f32 = 0.5;

#[derive(Debug, Clone)]
struct Pane {
    id: Id,
    bounds: Rectangle,
    content: Rectangle,
    offset: f32,
}

impl Pane {
    fn holds(&self, target: &Rectangle) -> bool {
        let content = self.content.expand(ROUNDING);
        let end = target.position() + Vector::new(target.width, target.height);
        content.contains(target.position()) && content.contains(end)
    }

    fn offset_showing(&self, target: &Rectangle) -> f32 {
        let height = self.bounds.height;
        let top = target.y - MARGIN - self.content.y;
        let bottom = target.y + target.height + MARGIN - self.content.y;
        let wanted = if bottom <= height {
            0.0
        } else if bottom - top > height {
            top
        } else {
            self.offset.clamp(bottom - height, top)
        };
        wanted.clamp(0.0, (self.content.height - height).max(0.0))
    }
}

struct Scroll(Vec<(Id, f32)>);

impl<T> Operation<T> for Scroll {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        _translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        for (pane, y) in &self.0 {
            if id == Some(pane) {
                state.scroll_to(AbsoluteOffset {
                    x: None,
                    y: Some(*y),
                });
            }
        }
    }
}

fn whole_and_unmoved(bounds: Rectangle, seen: Option<Rectangle>) -> bool {
    seen.is_some_and(|seen| {
        (seen.y - bounds.y).abs() < ROUNDING && (seen.height - bounds.height).abs() < ROUNDING
    })
}

fn around(target: &'static str) -> impl Selector<Output = (Rectangle, Vec<Pane>)> + Send + 'static {
    let wanted = Id::new(target);
    let mut panes = Vec::new();
    move |candidate: Candidate<'_>| match candidate {
        Candidate::Scrollable {
            id: Some(id),
            bounds,
            content_bounds,
            translation,
            ..
        } => {
            panes.push(Pane {
                id: id.clone(),
                bounds,
                content: content_bounds,
                offset: translation.y,
            });
            None
        }
        Candidate::Container {
            id: Some(id),
            bounds,
            visible_bounds,
        } if *id == wanted => {
            if whole_and_unmoved(bounds, visible_bounds) {
                panes.clear();
            }
            Some((bounds, std::mem::take(&mut panes)))
        }
        _ => None,
    }
}

fn scroll(found: Option<(Rectangle, Vec<Pane>)>) -> Scroll {
    let Some((mut target, panes)) = found else {
        return Scroll(Vec::new());
    };
    let mut offsets = Vec::new();
    for pane in panes.into_iter().rev() {
        if pane.holds(&target) {
            let offset = pane.offset_showing(&target);
            target.y -= offset;
            offsets.push((pane.id, offset));
        }
    }
    Scroll(offsets)
}

pub(super) fn show<T: Send + 'static>(target: &'static str) -> Task<T> {
    operate(operation::then(around(target).find(), scroll))
}
