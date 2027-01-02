// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;
use bonk_hal::{Disk, format_size};
use iced::Element;
use iced::widget::{Row, button, column, progress_bar, row, text};

use bonk_ui::stop::Job;
use bonk_ui::text as phrases;
use bonk_ui::vault::{VaultAction, VaultButton, VaultConfirmation, VaultWords};

use crate::theme;

use super::super::{App, Focus, Message, VaultState};
use super::steady::steady;
use super::{boxed, reason, report, ring, warning};

struct Look {
    label: String,
    free: bool,
    primary: bool,
}

fn look(label: &str, free: bool, primary: bool) -> Look {
    Look {
        label: label.to_owned(),
        free,
        primary,
    }
}

impl App {
    pub(super) fn vault_choice(&self, disk: &Disk) -> Option<Element<'_, Message>> {
        if self.vault.stands() || self.vault.disk_id() != Some(disk.id.as_str()) {
            return None;
        }
        self.vault_panel()
    }

    pub(super) fn vault_panel(&self) -> Option<Element<'_, Message>> {
        let lang = self.lang;
        let words = VaultWords::new(lang);
        let body: Element<'_, Message> = match &self.vault {
            VaultState::Closed => return None,
            VaultState::Busy {
                action,
                phase,
                done,
                total,
                rate,
                ..
            } => self.busy(*action, phase.map(|phase| (phase, *done, *total, *rate))),
            VaultState::NotVault { .. } => self.not_a_vault(&words),
            VaultState::Confirming { .. } => self.confirming(self.vault_confirmation()?),
            VaultState::Ready { images, .. } => self.ready(&words, images),
            VaultState::Finished { outcome, .. } => column![
                report(self.vault_report()?.explained(lang, outcome)),
                self.vault_row(),
            ]
            .spacing(8)
            .into(),
        };
        let panel = column![text(words.title).size(14)]
            .extend(
                self.vault_line()
                    .map(|line| Element::from(text(line).size(14))),
            )
            .push(body)
            .extend(self.vault_note().map(reason))
            .spacing(8);
        Some(boxed(panel.into()))
    }

    fn vault_row(&self) -> Element<'_, Message> {
        let buttons = self.vault.buttons().iter();
        Row::with_children(buttons.map(|button| self.vault_button(*button)))
            .wrap()
            .into()
    }

    pub(super) fn vault_button(&self, which: VaultButton) -> Element<'_, Message> {
        let look = self.vault_look(which);
        let (size, padding) = match which {
            VaultButton::Open => (13, [4, 10]),
            _ => (14, [6, 14]),
        };
        let drawn = button(text(look.label).size(size))
            .on_press_maybe(look.free.then(|| Message::Vault(which.message())))
            .padding(padding);
        let drawn = if look.primary {
            drawn.style(theme::primary_button)
        } else {
            drawn.style(theme::card_button(false))
        };
        let drawn = ring(drawn, self.has_focus(Focus::Vault(which)));
        if which == VaultButton::Confirm {
            steady(&self.erase_vault, drawn)
        } else {
            drawn
        }
    }

    fn vault_look(&self, which: VaultButton) -> Look {
        let lang = self.lang;
        let words = VaultWords::new(lang);
        let asked = self.vault_confirmation();
        match (which, asked) {
            (VaultButton::Open, _) => look(words.open, self.vault_hold().is_none(), false),
            (VaultButton::Prepare, _) => {
                look(words.prepare, self.vault_allows(VaultAction::Prepare), true)
            }
            (VaultButton::Add, _) => look(words.add, self.vault_allows(VaultAction::Add), true),
            (VaultButton::Update, _) => {
                look(words.update, self.vault_allows(VaultAction::Update), false)
            }
            (VaultButton::Close, _) => look(lang.pick("Close", "Fermer"), true, false),
            (VaultButton::Confirm, Some(asked)) => look(&asked.button, asked.allowed, true),
            (VaultButton::Confirm, None) => look(words.erase, false, true),
            (VaultButton::Back, Some(_)) => look(lang.pick("Cancel", "Annuler"), true, false),
            (VaultButton::Back, None) => look("OK", true, true),
            (VaultButton::Cancel, _) => look(
                self.cancel_label(Job::Vault),
                !self.stopping(Job::Vault),
                true,
            ),
        }
    }

    fn busy(
        &self,
        action: VaultAction,
        progress: Option<(Phase, u64, Option<u64>, f64)>,
    ) -> Element<'_, Message> {
        let lang = self.lang;
        let mut panel = column![text(VaultWords::busy(lang, action)).size(13)].spacing(8);
        if let Some((phase, done, total, rate)) = progress {
            let (line, fraction) = phrases::progress(lang, phase, done, total, rate);
            panel = panel
                .push(text(line).size(13))
                .push(progress_bar(0.0..=1.0, fraction).girth(14));
        }
        if action == VaultAction::List {
            return panel.into();
        }
        panel
            .push(text(self.plugged_note(Job::Vault)).size(13))
            .push(self.vault_row())
            .into()
    }

    fn not_a_vault(&self, words: &VaultWords) -> Element<'_, Message> {
        column![
            text(words.not_vault).size(13),
            text(words.secure_boot).size(13).color(theme::muted()),
            self.vault_row(),
        ]
        .spacing(8)
        .into()
    }

    fn ready<'a>(
        &'a self,
        words: &VaultWords,
        images: &'a [(String, u64)],
    ) -> Element<'a, Message> {
        let mut list = column![].spacing(2);
        if images.is_empty() {
            list = list.push(text(words.empty).size(13).color(theme::muted()));
        }
        for (name, size) in images {
            list = list.push(
                row![
                    text(format_size(*size, self.lang)).size(13).width(80),
                    text(name.as_str()).size(13).font(theme::MONO),
                ]
                .spacing(8),
            );
        }
        column![list, self.vault_row()].spacing(8).into()
    }

    fn confirming(&self, asked: VaultConfirmation) -> Element<'_, Message> {
        let lines = asked
            .lines
            .into_iter()
            .map(|line| text(line).size(13).into());
        iced::widget::column(lines)
            .extend(asked.warning.map(warning))
            .push(self.vault_row())
            .spacing(8)
            .into()
    }
}
