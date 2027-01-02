// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_ui::browse::FilterList;
use iced::Element;
use iced::widget::{TextInput, pick_list, text_input};

use crate::theme;

use super::super::Focus;
use super::{Message, stop};

pub(super) fn field<'a>(focus: &Focus, hint: &str, value: &str) -> TextInput<'a, Message> {
    let input = text_input(hint, value)
        .on_submit(Message::FieldSubmitted)
        .padding(8)
        .size(14)
        .style(theme::input_style);
    match focus.field() {
        Some(name) => input.id(name),
        None => input,
    }
}

pub(super) fn filter<'a, K: Copy + 'a>(
    list: FilterList<K>,
    focused: bool,
    message: impl Fn(K, Option<String>) -> Message + 'a,
) -> Element<'a, Message> {
    let (labels, shown) = (list.labels(), list.shown().to_owned());
    let filter = pick_list(labels, Some(shown), move |label: String| {
        message(list.kind, list.id_of(&label))
    })
    .on_open(Message::FilterOpened)
    .text_size(13)
    .style(theme::filter_style(focused));
    stop(filter, focused).into()
}
