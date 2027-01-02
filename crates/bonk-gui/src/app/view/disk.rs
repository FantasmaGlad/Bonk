// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::{Disk, Eligibility, format_size, state_label, verdict_badge};
use bonk_ui::disk as disk_text;
use iced::widget::{button, column, container, row, text};
use iced::{Element, Fill};

use crate::theme;

use super::super::{App, Focus, Message};
use super::{ring, stop};

impl App {
    pub(super) fn internal_dialog<'a>(&self, disk: &Disk) -> Element<'a, Message> {
        let lang = self.lang;
        container(
            column![
                text(lang.pick("WARNING: INTERNAL DISK", "ATTENTION : DISQUE INTERNE")).size(18),
                text(format!(
                    "{} ({}, {}) {}",
                    disk.path,
                    disk.model,
                    format_size(disk.size_bytes, lang),
                    lang.pick(
                        "is part of this machine. All its data will be erased, with no way back.",
                        "fait partie de cette machine. Toutes ses données seront effacées, sans retour possible.",
                    ),
                ))
                .size(14),
                row![
                    ring(
                        button(text(lang.pick("Give up", "Renoncer")).size(14))
                            .on_press(Message::CloseInternal)
                            .padding([6, 14])
                            .style(theme::primary_button),
                        self.has_focus(Focus::GiveUp),
                    ),
                    ring(
                        button(text(self.internal_button()).size(14))
                            .on_press_maybe(self.write_ready().then_some(Message::ConfirmInternal))
                            .padding([6, 14])
                            .style(theme::warn_button),
                        self.has_focus(Focus::EraseInternal),
                    ),
                ]
                .spacing(12)
                .wrap(),
            ]
            .spacing(12)
            .max_width(520),
        )
        .padding(20)
        .style(theme::panel)
        .into()
    }

    pub(super) fn card<'a>(&'a self, disk: &'a Disk, verdict: Eligibility) -> Element<'a, Message> {
        let lang = self.lang;
        let selected = self.selected.as_deref() == Some(disk.id.as_str());
        let top = row![
            text(disk.model.as_str()).size(16).width(Fill),
            text(verdict_badge(&verdict, lang)).size(14),
        ];
        let mut content = column![top, text(disk_text::facts(lang, disk)).size(13)].spacing(4);
        if !matches!(
            &verdict,
            Eligibility::Offered {
                warning: bonk_hal::Warning::None
            }
        ) {
            content = content.push(
                text(state_label(&verdict, lang))
                    .size(13)
                    .color(theme::muted()),
            );
        }
        if selected && self.details {
            for line in disk_text::details(lang, disk) {
                content = content.push(text(line).size(12).font(theme::MONO).color(theme::muted()));
            }
        }
        let focused = self.has_focus(Focus::Disk(disk.id.clone()));
        let card = button(content)
            .on_press(Message::Select(disk.id.clone()))
            .padding(12)
            .width(Fill)
            .style(theme::card(selected, focused));
        stop(card, focused).into()
    }

    pub(super) fn details_toggle(&self) -> Element<'_, Message> {
        ring(
            button(text(disk_text::details_button(self.lang, self.details)).size(13))
                .on_press(Message::ToggleDetails)
                .padding([2, 8])
                .style(theme::link_button),
            self.has_focus(Focus::Details),
        )
    }
}
