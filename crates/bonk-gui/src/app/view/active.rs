// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::{CopyNumber, Phase};
use iced::Element;
use iced::widget::{Column, button, column, progress_bar, text};

use bonk_ui::report::Report;
use bonk_ui::stop::Job;
use bonk_ui::text as phrases;

use crate::theme;
use crate::transfer::Outcome;

use super::super::{App, Focus, Message, VaultState, WriteState};
use super::{boxed, report, ring};

impl App {
    pub(in crate::app) fn standing(&self) -> [bool; 4] {
        [
            matches!(self.write, WriteState::Running { .. }),
            matches!(self.write, WriteState::Finished { .. }),
            self.vault.is_busy() && !self.vault.reads(),
            matches!(self.vault, VaultState::Finished { .. }),
        ]
    }

    pub(super) fn active_panels(&self) -> Option<Element<'_, Message>> {
        let vault = self.vault.stands().then(|| self.vault_panel()).flatten();
        let panels: Vec<_> = self.write_progress().into_iter().chain(vault).collect();
        (!panels.is_empty()).then(|| Column::with_children(panels).spacing(8).into())
    }

    fn write_progress(&self) -> Option<Element<'_, Message>> {
        match &self.write {
            WriteState::Running {
                phase,
                done,
                total,
                rate,
                copy,
                ..
            } => Some(boxed(
                self.running_panel(*phase, *done, *total, *rate, *copy),
            )),
            WriteState::Finished { outcome, .. } => Some(boxed(self.finished_panel(outcome))),
            WriteState::Idle | WriteState::Draft { .. } => None,
        }
    }

    fn running_panel(
        &self,
        phase: Phase,
        done: u64,
        total: Option<u64>,
        rate: f64,
        copy: Option<CopyNumber>,
    ) -> Element<'_, Message> {
        let lang = self.lang;
        let (line, fraction) = phrases::progress(lang, phase, done, total, rate);
        let disc = copy.map(|copy| text(bonk_ui::burn::text::copy_line(lang, copy)).size(14));
        let free = self.may_stop(Job::Write);
        let named = [&self.writing.image, &self.writing.target]
            .into_iter()
            .filter(|line| !line.is_empty())
            .map(|line| text(line.as_str()).size(14).into());
        column(named)
            .push(text(self.plugged_note(Job::Write)).size(13))
            .extend(disc.map(Element::from))
            .push(text(line).size(14))
            .push(progress_bar(0.0..=1.0, fraction).girth(14))
            .push(ring(
                button(text(self.cancel_label(Job::Write)).size(14))
                    .on_press_maybe(free.then_some(Message::CancelWrite))
                    .padding([6, 14])
                    .style(theme::primary_button),
                self.has_focus(Focus::Action),
            ))
            .spacing(8)
            .into()
    }

    fn finished_panel<'a>(&'a self, outcome: &Outcome) -> Element<'a, Message> {
        let lang = self.lang;
        let shown = Report::of_write(lang, outcome, &self.writing).explained(lang, outcome);
        column![
            report(shown),
            ring(
                button(text(lang.pick("Close", "Fermer")).size(14))
                    .on_press(Message::DismissWrite)
                    .padding([6, 14])
                    .style(theme::primary_button),
                self.has_focus(Focus::Action),
            ),
        ]
        .spacing(8)
        .into()
    }
}
