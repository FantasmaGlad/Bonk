// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{Column, column, container, scrollable, text};
use iced::{Element, Fill};

use bonk_ui::errors::technical;

use crate::theme;

use super::super::navigation::LIST;
use super::super::{App, Message};

impl App {
    pub(super) fn disk_list(&self) -> Element<'_, Message> {
        let cards = Column::with_children(self.disk_cards(false));
        scrollable(cards.spacing(8).width(Fill))
            .id(LIST)
            .height(Fill)
            .into()
    }

    pub(super) fn disk_cards(&self, panels: bool) -> Vec<Element<'_, Message>> {
        let entries = self.entries();
        if let Some(error) = &self.error {
            return vec![self.detection_error(error)];
        }
        if entries.is_empty() && self.drives().is_empty() {
            let line = text(self.empty_line()).size(14).color(theme::muted());
            return vec![container(line).padding(12).into()];
        }
        let mut cards = Vec::new();
        for (disk, verdict) in entries {
            cards.push(self.card(disk, verdict));
            let selected = self.selected.as_deref() == Some(disk.id.as_str());
            if selected {
                cards.push(self.details_toggle());
            }
            if panels && selected {
                cards.extend(self.write_panel(disk));
                cards.extend(self.vault_choice(disk));
            }
        }
        cards.extend(self.drive_cards(panels));
        cards
    }

    fn detection_error<'a>(&'a self, error: &'a str) -> Element<'a, Message> {
        let lang = self.lang;
        container(
            column![
                text(lang.pick(
                    "ERROR: the disks could not be detected.",
                    "ERREUR : les disques n'ont pas pu être détectés."
                ))
                .size(16),
                text(technical(error)).size(14).color(theme::muted()),
                text(lang.pick(
                    "No disk is offered while detection fails.",
                    "Aucun disque n'est proposé tant que la détection échoue."
                ))
                .size(14)
                .color(theme::muted()),
            ]
            .spacing(6),
        )
        .padding(12)
        .style(theme::panel)
        .width(Fill)
        .into()
    }

    fn empty_line(&self) -> &'static str {
        let lang = self.lang;
        if self.loading && !self.answered {
            lang.pick("Detecting...", "Détection en cours...")
        } else if self.show_all {
            lang.pick("No disk detected.", "Aucun disque détecté.")
        } else {
            lang.pick(
                "No disk offered. Plug in a USB drive or an SD card. Settings can also show the disks this machine excludes, and why.",
                "Aucun disque proposé. Branchez une clé USB ou une carte SD. Les paramètres peuvent aussi montrer les disques que cette machine écarte, et pourquoi.",
            )
        }
    }
}
