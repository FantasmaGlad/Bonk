// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{button, checkbox, container, pick_list, text_input};
use iced::{Border, Color, Theme};

use super::palette::{RADIUS, colors};

fn border(color: Color, width: f32) -> Border {
    Border {
        color,
        width,
        radius: (*RADIUS).into(),
    }
}

fn pointed(status: button::Status) -> bool {
    matches!(status, button::Status::Hovered | button::Status::Pressed)
}

fn outline(status: button::Status, plain: Border) -> Border {
    if status == button::Status::Pressed {
        plain.color(colors().ink).width(2.0)
    } else {
        plain
    }
}

fn inactive(border: Border) -> button::Style {
    let c = colors();
    button::Style {
        background: Some(c.sunk.into()),
        text_color: c.muted,
        border,
        ..button::Style::default()
    }
}

pub(crate) fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    if status == button::Status::Disabled {
        return inactive(border(c.muted, 1.0));
    }
    let background = if pointed(status) {
        c.accent_strong
    } else {
        c.accent
    };
    button::Style {
        background: Some(background.into()),
        text_color: c.on_accent,
        border: outline(status, border(background, 0.0)),
        ..button::Style::default()
    }
}

pub(crate) fn warn_button(_theme: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    if status == button::Status::Disabled {
        return inactive(border(c.muted, 1.0));
    }
    button::Style {
        background: Some(
            if pointed(status) {
                c.warn_soft
            } else {
                c.surface
            }
            .into(),
        ),
        text_color: c.warn,
        border: outline(status, border(c.warn, 1.0)),
        ..button::Style::default()
    }
}

pub(crate) fn card_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    card(selected, false)
}

pub(crate) fn card(
    selected: bool,
    focused: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let c = colors();
        let (color, width) = if focused {
            (c.accent, 3.0)
        } else if selected {
            (c.accent, 2.0)
        } else if pointed(status) {
            (c.accent, 1.0)
        } else {
            (c.muted, 1.0)
        };
        if status == button::Status::Disabled {
            return inactive(border(color, width));
        }
        button::Style {
            background: Some(if selected { c.accent_soft } else { c.surface }.into()),
            text_color: c.ink,
            border: outline(status, border(color, width)),
            ..button::Style::default()
        }
    }
}

pub(crate) fn menu_panel(theme: &Theme) -> container::Style {
    container::Style {
        border: border(colors().muted, 1.0),
        ..panel(theme)
    }
}

fn mix(under: Color, over: Color, share: f32) -> Color {
    let channel = |under: f32, over: f32| under + (over - under) * share;
    Color::from_rgb(
        channel(under.r, over.r),
        channel(under.g, over.g),
        channel(under.b, over.b),
    )
}

pub(crate) fn menu_row(
    chosen: bool,
    focused: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let c = colors();
        let plain = if chosen { c.accent_soft } else { c.surface };
        let background = if pointed(status) {
            mix(plain, c.ink, 0.1)
        } else {
            plain
        };
        button::Style {
            background: Some(background.into()),
            text_color: c.ink,
            border: outline(
                status,
                Border {
                    color: c.accent,
                    width: if focused { 2.0 } else { 0.0 },
                    radius: (*RADIUS - 3.0).into(),
                },
            ),
            ..button::Style::default()
        }
    }
}

pub(crate) fn panel(_theme: &Theme) -> container::Style {
    let c = colors();
    container::Style {
        background: Some(c.surface.into()),
        border: border(Color::TRANSPARENT, 0.0),
        ..container::Style::default()
    }
}

pub(crate) fn checkbox_style(_theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let c = colors();
    let checked = match status {
        checkbox::Status::Active { is_checked }
        | checkbox::Status::Hovered { is_checked }
        | checkbox::Status::Disabled { is_checked } => is_checked,
    };
    checkbox::Style {
        background: if checked { c.accent } else { c.surface }.into(),
        icon_color: c.on_accent,
        border: Border {
            color: if checked { c.accent } else { c.muted },
            width: 2.0,
            radius: 4.0.into(),
        },
        text_color: Some(c.ink),
    }
}

pub(crate) fn focus_ring(focused: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        border: Border {
            color: if focused {
                colors().accent
            } else {
                Color::TRANSPARENT
            },
            width: 2.0,
            radius: (*RADIUS + 2.0).into(),
        },
        ..container::Style::default()
    }
}

pub(crate) fn filter_style(
    focused: bool,
) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |theme, status| {
        let plain = pick_list::default(theme, status);
        if !focused {
            return plain;
        }
        pick_list::Style {
            border: plain.border.color(colors().accent).width(3.0),
            ..plain
        }
    }
}

pub(crate) fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let c = colors();
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: c.surface.into(),
        border: border(
            if focused { c.accent } else { c.muted },
            if focused { 2.0 } else { 1.0 },
        ),
        icon: c.muted,
        placeholder: c.muted,
        value: c.ink,
        selection: c.accent_soft,
    }
}

pub(crate) fn link_button(_theme: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    button::Style {
        background: None,
        text_color: if pointed(status) {
            c.accent_strong
        } else {
            c.accent
        },
        border: outline(status, border(Color::TRANSPARENT, 0.0)),
        ..button::Style::default()
    }
}

pub(crate) fn round_button(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let c = colors();
        let (background, color) = match status {
            button::Status::Disabled => (c.sunk, c.muted),
            _ if on => (c.accent, c.accent),
            status if pointed(status) => (c.accent_soft, c.accent),
            _ => (c.surface, c.muted),
        };
        button::Style {
            background: Some(background.into()),
            border: outline(
                status,
                Border {
                    color,
                    width: 1.0,
                    radius: f32::MAX.into(),
                },
            ),
            ..button::Style::default()
        }
    }
}

pub(crate) fn warning_banner(_theme: &Theme) -> container::Style {
    let c = colors();
    container::Style {
        background: Some(c.warn_soft.into()),
        text_color: Some(c.warn),
        border: border(Color::TRANSPARENT, 0.0),
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use iced::Background;

    use super::*;
    use crate::theme::palette_tests::{contrast, draw_with};

    const PALETTES: [&str; 4] = ["light", "dark", "incognito_light", "incognito_dark"];

    fn fill(style: &button::Style) -> Color {
        let Some(Background::Color(fill)) = style.background else {
            unreachable!("filled with one color");
        };
        fill
    }

    fn row(chosen: bool, focused: bool, status: button::Status) -> (Color, Border) {
        let style = menu_row(chosen, focused)(&Theme::Light, status);
        (fill(&style), style.border)
    }

    fn buttons(status: button::Status) -> [(&'static str, button::Style); 3] {
        let theme = &Theme::Light;
        [
            ("main", primary_button(theme, status)),
            ("second", card_button(false)(theme, status)),
            ("warning", warn_button(theme, status)),
        ]
    }

    #[test]
    fn an_inactive_button_is_sunk_and_still_read_in_every_palette() {
        use button::Status::{Active, Disabled};
        for palette in PALETTES {
            draw_with(palette, || {
                let c = colors();
                for ((name, on), (_, off)) in buttons(Active).iter().zip(&buttons(Disabled)) {
                    let at = format!("{palette} {name}");
                    assert_eq!(fill(off), c.sunk, "{at}");
                    assert_eq!(off.text_color, c.muted, "{at}");
                    assert_eq!(off.border, border(c.muted, 1.0), "{at}");
                    for style in [on, off] {
                        assert!(contrast(style.text_color, fill(style)) >= 4.5, "{at}");
                    }
                    for around in [c.sunk, c.surface, c.paper] {
                        assert!(contrast(off.border.color, around) >= 3.0, "{at}");
                    }
                    assert!(fill(on) != fill(off) && on.text_color != off.text_color);
                }
                assert!(contrast(c.accent, c.sunk) >= 3.0, "{palette}");
            });
        }
    }

    #[test]
    fn a_chosen_button_stays_marked_when_inactive() {
        for palette in PALETTES {
            draw_with(palette, || {
                let c = colors();
                let style = card_button(true)(&Theme::Light, button::Status::Disabled);
                assert_eq!(style.border, border(c.accent, 2.0), "{palette}");
                assert_eq!((fill(&style), style.text_color), (c.sunk, c.muted));
                assert!(contrast(c.accent, c.sunk) >= 3.0, "{palette}");
            });
        }
    }

    #[test]
    fn a_pressed_button_differs_from_a_hovered_one() {
        use button::Status::{Active, Hovered, Pressed};
        for palette in PALETTES {
            draw_with(palette, || {
                let c = colors();
                let main = |status| fill(&primary_button(&Theme::Light, status));
                assert!(contrast(main(Hovered), main(Active)) >= 1.2, "{palette}");
                for ((name, held), (_, over)) in buttons(Pressed).iter().zip(&buttons(Hovered)) {
                    let at = format!("{palette} {name}");
                    assert_eq!(held.border, border(c.ink, 2.0), "{at}");
                    assert_ne!(held.border, over.border, "{at}");
                    assert!(contrast(held.text_color, fill(held)) >= 4.5, "{at}");
                }
            });
        }
    }

    #[test]
    fn a_menu_row_has_no_border_and_its_focus_stands_out() {
        use button::Status::{Active, Hovered};
        for palette in PALETTES {
            draw_with(palette, || {
                for (chosen, status) in [
                    (false, Active),
                    (true, Active),
                    (false, Hovered),
                    (true, Hovered),
                ] {
                    let (plain, border) = row(chosen, false, status);
                    assert!(border.width == 0.0, "{palette}: a row has its own box");
                    let (fill, ring) = row(chosen, true, status);
                    assert_eq!(fill, plain, "{palette}: focus and choice stay apart");
                    assert!(ring.width >= 2.0);
                    assert!(contrast(colors().ink, fill) >= 4.5, "{palette} {chosen}");
                    assert!(contrast(ring.color, fill) >= 3.0, "{palette} {chosen}");
                }
                let fill = |chosen, status| row(chosen, false, status).0;
                assert!(fill(false, Active) != fill(true, Active));
                assert!(fill(false, Hovered) != fill(true, Active));
                for chosen in [false, true] {
                    let hover = contrast(fill(chosen, Hovered), fill(chosen, Active));
                    assert!(hover >= 1.15, "{palette} {chosen}: {hover:.2}");
                }
                assert!(menu_panel(&Theme::Light).border.width == 1.0);
            });
        }
    }
}
