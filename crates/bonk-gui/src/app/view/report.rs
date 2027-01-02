// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::report::Report;
use iced::Element;
use iced::widget::{column, text};

use crate::theme;

use super::super::Message;

pub(super) fn report<'a>(report: Report) -> Element<'a, Message> {
    let details = report
        .details
        .into_iter()
        .map(|line| text(line).size(13).color(theme::muted()).into());
    column![text(report.title).size(14)]
        .extend(report.state.map(|line| text(line).size(14).into()))
        .extend(report.next.map(|line| text(line).size(14).into()))
        .extend(details)
        .spacing(6)
        .into()
}
