// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{
    Column, center, column, container, opaque, responsive, row, scrollable, stack, text,
};
use iced::{Element, Fill};

use crate::theme;

use bonk_ui::settings::{LangChoice, Screen};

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
pub(super) mod menu;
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
const DISKS_WIDTH: f32 = 360.0;

use report::report;

pub(super) fn ring<'a>(
    content: impl Into<Element<'a, Message>>,
    focused: bool,
) -> Element<'a, Message> {
    container(content)
        .padding(6)
        .style(theme::focus_ring(focused))
        .into()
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

impl App {
    pub(crate) fn view(&self) -> Element<'_, Message> {
        let page = match self.screen {
            Screen::Main => self.main_page(),
            Screen::Settings => self.settings_page(&LangChoice::ALL),
            Screen::Library => self.library_page(),
            Screen::Catalog => self.catalog_page(),
        };
        let window = container(page).padding(20).width(Fill).height(Fill);
        let dialog = match (self.close_dialog(), self.internal_to_confirm()) {
            (Some(dialog), _) => self.closing_dialog(dialog),
            (None, Some(disk)) => self.internal_dialog(disk),
            (None, None) => return window.into(),
        };
        stack![window, opaque(center(dialog))].into()
    }

    fn main_page(&self) -> Element<'_, Message> {
        let mut content = column![self.header(self.entries().len())].spacing(14);
        if let Some(notice) = self.requested_notice() {
            content = content.push(notice);
        }
        let body = responsive(move |size| {
            if size.width >= WIDE {
                self.wide_body()
            } else {
                self.narrow_body()
            }
        });
        content.push(body).push(self.command_bar()).into()
    }

    fn narrow_body(&self) -> Element<'_, Message> {
        let list = self.disk_list(self.entries(), true);
        match self.active_panels() {
            Some(panel) => column![panel, list].spacing(8).into(),
            None => list,
        }
    }

    fn wide_body(&self) -> Element<'_, Message> {
        let side = self.side_panels().unwrap_or_else(|| {
            container(text(self.side_hint()).size(14).color(theme::muted()))
                .padding(12)
                .into()
        });
        row![
            container(self.disk_list(self.entries(), false)).width(DISKS_WIDTH),
            scrollable(container(side).padding([0, 4]))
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
        self.focus.as_ref() == Some(&target)
    }
}
