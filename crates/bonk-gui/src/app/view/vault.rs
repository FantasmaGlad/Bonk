// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;
use bonk_hal::{Disk, Lang, format_size};
use iced::Element;
use iced::widget::{button, column, progress_bar, row, text};

use bonk_ui::stop::Job;
use bonk_ui::text as phrases;
use bonk_ui::vault::{VaultAction, VaultConfirmation, VaultWords};

use crate::theme;

use super::super::{App, Message, VaultMessage, VaultState};
use super::steady::{Place, steady};
use super::{boxed, reason, report, warning};

fn action_button<'a>(
    label: impl text::IntoFragment<'a>,
    message: Option<VaultMessage>,
    primary: bool,
) -> Element<'a, Message> {
    let button = button(text(label).size(14))
        .on_press_maybe(message.map(Message::Vault))
        .padding([6, 14]);
    if primary {
        button.style(theme::primary_button).into()
    } else {
        button.style(theme::card_button(false)).into()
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
            VaultState::Confirming { .. } => {
                confirming(lang, self.vault_confirmation()?, &self.erase_vault)
            }
            VaultState::Ready { images, .. } => self.ready(&words, images),
            VaultState::Finished { outcome, .. } => column![
                report(self.vault_report()?.explained(lang, outcome)),
                action_button("OK", Some(VaultMessage::Back), true),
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

    fn held_button<'a>(
        &self,
        label: &'a str,
        action: VaultAction,
        message: VaultMessage,
        primary: bool,
    ) -> Element<'a, Message> {
        let allowed = self.vault_allows(action);
        action_button(label, allowed.then_some(message), primary)
    }

    fn busy<'a>(
        &self,
        action: VaultAction,
        progress: Option<(Phase, u64, Option<u64>, f64)>,
    ) -> Element<'a, Message> {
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
        let free = !self.stopping(Job::Vault);
        panel
            .push(text(self.plugged_note(Job::Vault)).size(13))
            .push(action_button(
                self.cancel_label(Job::Vault),
                free.then_some(VaultMessage::Cancel),
                true,
            ))
            .into()
    }

    fn not_a_vault<'a>(&self, words: &VaultWords) -> Element<'a, Message> {
        column![
            text(words.not_vault).size(13),
            text(words.secure_boot).size(13).color(theme::muted()),
            row![
                self.held_button(
                    words.prepare,
                    VaultAction::Prepare,
                    VaultMessage::Prepare,
                    true
                ),
                close(self.lang),
            ]
            .spacing(8),
        ]
        .spacing(8)
        .into()
    }

    fn ready<'a>(&self, words: &VaultWords, images: &'a [(String, u64)]) -> Element<'a, Message> {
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
        column![
            list,
            row![
                self.held_button(words.add, VaultAction::Add, VaultMessage::Browse, true),
                self.held_button(
                    words.update,
                    VaultAction::Update,
                    VaultMessage::Update,
                    false
                ),
                close(self.lang),
            ]
            .spacing(8),
        ]
        .spacing(8)
        .into()
    }
}

fn close<'a>(lang: Lang) -> Element<'a, Message> {
    action_button(
        lang.pick("Close", "Fermer"),
        Some(VaultMessage::Close),
        false,
    )
}

fn confirming<'a>(lang: Lang, asked: VaultConfirmation, place: &'a Place) -> Element<'a, Message> {
    let mut panel = column![].spacing(8);
    for line in asked.lines {
        panel = panel.push(text(line).size(13));
    }
    let warning = asked.warning.map(warning);
    panel
        .extend(warning)
        .push(
            row![
                steady(
                    place,
                    action_button(
                        asked.button,
                        asked.allowed.then_some(VaultMessage::Confirm),
                        true
                    )
                ),
                action_button(
                    lang.pick("Cancel", "Annuler"),
                    Some(VaultMessage::Back),
                    false
                ),
            ]
            .spacing(8),
        )
        .into()
}
