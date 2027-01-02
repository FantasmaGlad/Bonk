// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{PickList, TextInput, pick_list, text_input};

use crate::theme;

use super::Message;

pub(super) fn field<'a>(hint: &str, value: &str) -> TextInput<'a, Message> {
    text_input(hint, value)
        .on_submit(Message::FieldSubmitted)
        .padding(8)
        .size(14)
        .style(theme::input_style)
}

type Filter<'a> = PickList<'a, String, Vec<String>, String, Message>;

pub(super) fn filter<'a>(
    options: Vec<String>,
    shown: String,
    chosen: impl Fn(String) -> Message + 'a,
) -> Filter<'a> {
    pick_list(options, Some(shown), chosen)
        .on_open(Message::FilterOpened)
        .text_size(13)
}
