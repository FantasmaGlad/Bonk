// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{
    Column, Container, center, column, container, opaque, responsive, row, scrollable, stack, text,
};
use iced::{Element, Fill, Padding};

use crate::theme;

use bonk_ui::settings::{LangChoice, Screen};

use super::navigation::{PAGE, SIDE};
use super::reveal::FOCUSED;
use super::{App, Focus, Message};

mod active;
mod browse;
mod burn;
mod closing;
mod command_bar;
mod disk;
mod field;
mod header;
mod incognito;
mod languages;
mod library;
mod list;
mod menu;
mod panel;
mod proxy;
mod report;
mod settings;
mod steady;
pub(crate) use steady::Place;
mod vault;

#[cfg(test)]
pub(super) use bonk_ui::text::seconds_left;

pub(super) const WIDE: f32 = 900.0;
const NARROW: f32 = 640.0;
const DISKS_WIDTH: f32 = 360.0;
const SCROLLBAR: f32 = 16.0;

use report::report;

pub(super) fn ring<'a>(
    content: impl Into<Element<'a, Message>>,
    focused: bool,
) -> Element<'a, Message> {
    stop(content, focused)
        .padding(6)
        .style(theme::focus_ring(focused))
        .into()
}

pub(super) fn stop<'a>(
    content: impl Into<Element<'a, Message>>,
    focused: bool,
) -> Container<'a, Message> {
    let stop = container(content);
    if focused { stop.id(FOCUSED) } else { stop }
}

pub(super) fn boxed<'a>(body: Element<'a, Message>) -> Element<'a, Message> {
    container(body)
        .padding(12)
        .width(Fill)
        .style(theme::panel)
        .into()
}

pub(super) fn reason<'a>(line: String) -> Element<'a, Message> {
    text(line).size(13).color(theme::muted()).into()
}

pub(super) fn warning<'a>(line: &'a str) -> Element<'a, Message> {
    container(text(line).size(13))
        .padding([8, 12])
        .width(Fill)
        .style(theme::warning_banner)
        .into()
}

pub(super) fn beside_the_scrollbar(narrow: bool, margin: f32) -> Padding {
    let right = if narrow { SCROLLBAR } else { margin };
    Padding::ZERO.left(margin).right(right)
}

fn scrolled(body: Column<'_, Message>) -> Element<'_, Message> {
    scrollable(body).id(PAGE).height(Fill).into()
}

impl App {
    pub(crate) fn view(&self) -> Element<'_, Message> {
        responsive(move |size| self.window(size.width < NARROW)).into()
    }

    fn window(&self, narrow: bool) -> Element<'_, Message> {
        let page = match self.screen {
            Screen::Main => self.main_page(narrow),
            Screen::Settings => self.settings_page(&LangChoice::ALL, narrow),
            Screen::Library => self.library_page(narrow),
            Screen::Catalog => self.catalog_page(narrow),
        };
        let window = container(page).padding(20).width(Fill).height(Fill);
        let dialog = match (self.close_dialog(), self.internal_to_confirm()) {
            (Some(dialog), _) => self.closing_dialog(dialog),
            (None, Some(disk)) => self.internal_dialog(disk),
            (None, None) => return window.into(),
        };
        stack![window, opaque(center(dialog))].into()
    }

    fn main_page(&self, narrow: bool) -> Element<'_, Message> {
        let content = column![self.header(self.entries().len(), narrow)]
            .extend(self.requested_notice())
            .spacing(14);
        if narrow {
            let body = self.narrow_body().push(self.command_bar());
            let body = body.padding(beside_the_scrollbar(narrow, 0.0));
            return content.push(scrolled(body)).into();
        }
        let body = responsive(move |size| {
            if size.width >= WIDE {
                self.wide_body()
            } else {
                scrolled(self.narrow_body())
            }
        });
        content.push(body).push(self.command_bar()).into()
    }

    fn narrow_body(&self) -> Column<'_, Message> {
        Column::new()
            .extend(self.active_panels())
            .extend(self.disk_cards(true))
            .spacing(8)
            .width(Fill)
    }

    fn wide_body(&self) -> Element<'_, Message> {
        let side = self.side_panels().unwrap_or_else(|| {
            container(text(self.side_hint()).size(14).color(theme::muted()))
                .padding(12)
                .into()
        });
        row![
            container(self.disk_list()).width(DISKS_WIDTH),
            scrollable(container(side).padding([0, 4]))
                .id(SIDE)
                .height(Fill)
                .width(Fill),
        ]
        .spacing(16)
        .into()
    }

    fn side_panels(&self) -> Option<Element<'_, Message>> {
        let entries = self.entries();
        let find = |id: &str| {
            entries
                .iter()
                .find(|(disk, _)| disk.id == id)
                .map(|(disk, _)| *disk)
        };
        let write = self.selected.as_deref().and_then(find);
        let burner = self.selected.as_deref().and_then(|id| self.drive(id));
        let panels: Vec<_> = [
            self.active_panels(),
            write.and_then(|disk| self.write_panel(disk)),
            write.and_then(|disk| self.vault_choice(disk)),
            burner.and_then(|drive| self.burn_panel(drive)),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!panels.is_empty()).then(|| Column::with_children(panels).spacing(8).into())
    }

    fn side_hint(&self) -> &'static str {
        if !self.drives().is_empty() {
            return bonk_ui::burn::text::side_hint(self.lang);
        }
        self.lang.pick(
            "Choose a disk to write an image to it.",
            "Choisissez un disque pour y écrire une image.",
        )
    }

    pub(super) fn has_focus(&self, target: Focus) -> bool {
        self.shows_focus(&target)
    }
}
