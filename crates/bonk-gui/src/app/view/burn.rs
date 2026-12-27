// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Instant;

use bonk_ops::job::DriveInfo;
use bonk_ui::burn::text as words;
use bonk_ui::recap;
use iced::widget::{Column, button, column, container, row, text, text_input};
use iced::{Element, Fill};

use crate::theme;

use super::super::{App, BurnMessage, Focus, Message, WriteState};
use super::{boxed, ring};

impl App {
    pub(super) fn drive_cards(&self, panels: bool) -> Vec<Element<'_, Message>> {
        let drives = self.drives();
        let mut cards: Vec<Element<'_, Message>> = Vec::new();
        if !drives.is_empty() {
            cards.push(
                text(words::heading(self.lang))
                    .size(13)
                    .color(theme::muted())
                    .into(),
            );
        }
        for drive in drives {
            cards.push(self.drive_card(drive));
            if self.selected.as_deref() != Some(drive.id.as_str()) {
                continue;
            }
            cards.push(self.details_toggle());
            if panels && let Some(panel) = self.burn_panel(drive) {
                cards.push(panel);
            }
        }
        cards
    }

    fn drive_card<'a>(&'a self, drive: &'a DriveInfo) -> Element<'a, Message> {
        let lang = self.lang;
        let selected = self.selected.as_deref() == Some(drive.id.as_str());
        let top = row![
            text(drive.model.as_str()).size(16).width(Fill),
            text(words::badge(lang, drive)).size(14),
        ];
        let mut content = column![
            top,
            text(words::facts(lang, drive)).size(13),
            text(words::disc_line(lang, drive))
                .size(13)
                .color(theme::muted()),
        ]
        .spacing(4);
        if selected && self.details {
            for line in words::details(lang, drive) {
                content = content.push(text(line).size(12).font(theme::MONO).color(theme::muted()));
            }
        }
        let focused = self.has_focus(Focus::Disk(drive.id.clone()));
        button(content)
            .on_press(Message::Select(drive.id.clone()))
            .padding(12)
            .width(Fill)
            .style(theme::card(selected, focused))
            .into()
    }

    pub(super) fn burn_panel<'a>(&'a self, drive: &'a DriveInfo) -> Option<Element<'a, Message>> {
        let WriteState::Draft {
            disk_id,
            image,
            hash,
            chosen,
            ..
        } = &self.write
        else {
            return None;
        };
        (disk_id == &drive.id).then(|| boxed(self.burn_draft(drive, image, hash, *chosen)))
    }

    fn burn_draft<'a>(
        &'a self,
        drive: &'a DriveInfo,
        image: &'a str,
        hash: &'a str,
        chosen: Instant,
    ) -> Element<'a, Message> {
        let lang = self.lang;
        let mut panel = column![text(words::title(lang)).size(14)]
            .spacing(8)
            .extend(self.image_choice(image));
        if self.advanced {
            panel = panel
                .push(self.image_row(image, words::image_hint(lang)))
                .push(self.hash_input(hash, words::hash_hint(lang)));
        }
        panel = panel.push(self.option_box(
            self.burn.erase,
            words::erase_label(lang),
            Some(|on| Message::Burn(BurnMessage::ToggleErase(on))),
            Focus::Erase,
        ));
        if self.advanced {
            panel = panel.extend(self.burn_options());
        }
        panel
            .push(self.burn_recap(drive, image, hash, chosen))
            .into()
    }

    fn burn_options(&self) -> [Element<'_, Message>; 4] {
        let lang = self.lang;
        [
            self.option_box(
                self.burn.test,
                words::test_label(lang),
                Some(|on| Message::Burn(BurnMessage::ToggleTest(on))),
                Focus::Test,
            ),
            self.burn_entry(
                words::speed_label(lang),
                words::speed_hint(lang),
                &self.burn.speed,
                |typed| Message::Burn(BurnMessage::Speed(typed)),
                Focus::Speed,
            ),
            self.burn_entry(
                words::copies_label(lang),
                words::copies_hint(lang),
                &self.burn.copies,
                |typed| Message::Burn(BurnMessage::Copies(typed)),
                Focus::Copies,
            ),
            self.option_box(
                self.burn.verify,
                words::verify_label(lang),
                Some(|on| Message::Burn(BurnMessage::ToggleVerify(on))),
                Focus::Verify,
            ),
        ]
    }

    fn burn_entry<'a>(
        &'a self,
        label: &'a str,
        hint: &'a str,
        typed: &'a str,
        input: fn(String) -> Message,
        focus: Focus,
    ) -> Element<'a, Message> {
        row![
            ring(
                text_input(hint, typed)
                    .on_input(input)
                    .padding(8)
                    .size(14)
                    .width(180)
                    .style(theme::input_style),
                self.has_focus(focus),
            ),
            text(label).size(13),
        ]
        .spacing(8)
        .align_y(iced::Center)
        .into()
    }

    fn burn_recap<'a>(
        &'a self,
        drive: &'a DriveInfo,
        image: &'a str,
        hash: &'a str,
        chosen: Instant,
    ) -> Element<'a, Message> {
        let lang = self.lang;
        let elapsed = chosen.elapsed();
        let empty = image.trim().is_empty();
        let refusal = self.burn_refusal(image, hash);
        let ready = self.write_ready(image, elapsed) && refusal.is_none();
        let refused = refusal.map(|reason| -> Element<'a, Message> {
            text(reason).size(13).color(theme::muted()).into()
        });
        column![
            text(recap::image_line(lang, &self.catalog, image)).size(14),
            text(words::drive_line(lang, drive)).size(14),
            text(words::disc_line(lang, drive)).size(14),
            self.burn_warnings(),
            ring(
                button(text(words::button(lang, elapsed, empty)).size(14))
                    .on_press_maybe(ready.then_some(Message::StartWrite))
                    .padding([6, 14])
                    .style(theme::primary_button),
                self.has_focus(Focus::Action),
            ),
        ]
        .extend(refused)
        .spacing(8)
        .into()
    }

    fn burn_warnings(&self) -> Element<'_, Message> {
        let lines = words::warnings(self.lang, &self.burn)
            .into_iter()
            .map(|line| text(line).size(13).into());
        container(Column::with_children(lines).spacing(4))
            .padding([8, 12])
            .width(Fill)
            .style(theme::warning_banner)
            .into()
    }
}
