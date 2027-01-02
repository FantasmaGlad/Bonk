// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::widget::{button, checkbox, container, text_input};
use iced::{Border, Color, Theme};

use super::palette::{RADIUS, colors};

fn border(color: Color, width: f32) -> Border {
    Border {
        color,
        width,
        radius: (*RADIUS).into(),
    }
}

fn pressed(status: button::Status) -> bool {
    matches!(status, button::Status::Hovered | button::Status::Pressed)
}

pub(crate) fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    let background = match status {
        button::Status::Disabled => c.muted,
        status if pressed(status) => c.accent_strong,
        _ => c.accent,
    };
    button::Style {
        background: Some(background.into()),
        text_color: c.on_accent,
        border: border(background, 0.0),
        ..button::Style::default()
    }
}

pub(crate) fn warn_button(_theme: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    button::Style {
        background: Some(
            if pressed(status) {
                c.warn_soft
            } else {
                c.surface
            }
            .into(),
        ),
        text_color: c.warn,
        border: border(c.warn, 1.0),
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
        let (outline, width) = if focused {
            (c.accent, 3.0)
        } else if selected {
            (c.accent, 2.0)
        } else if pressed(status) {
            (c.accent, 1.0)
        } else {
            (c.muted, 1.0)
        };
        button::Style {
            background: Some(if selected { c.accent_soft } else { c.surface }.into()),
            text_color: if status == button::Status::Disabled {
                c.muted
            } else {
                c.ink
            },
            border: border(outline, width),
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
        let background = if pressed(status) {
            mix(plain, c.ink, 0.1)
        } else {
            plain
        };
        button::Style {
            background: Some(background.into()),
            text_color: c.ink,
            border: Border {
                color: c.accent,
                width: if focused { 2.0 } else { 0.0 },
                radius: (*RADIUS - 3.0).into(),
            },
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
        text_color: if pressed(status) {
            c.accent_strong
        } else {
            c.accent
        },
        border: border(Color::TRANSPARENT, 0.0),
        ..button::Style::default()
    }
}

pub(crate) fn round_button(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let c = colors();
        let (background, outline) = match status {
            button::Status::Disabled => (c.sunk, c.muted),
            _ if on => (c.accent, c.accent),
            status if pressed(status) => (c.accent_soft, c.accent),
            _ => (c.surface, c.muted),
        };
        button::Style {
            background: Some(background.into()),
            border: Border {
                color: outline,
                width: 1.0,
                radius: f32::MAX.into(),
            },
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

    fn row(chosen: bool, focused: bool, status: button::Status) -> (Color, Border) {
        let style = menu_row(chosen, focused)(&Theme::Light, status);
        let Some(Background::Color(fill)) = style.background else {
            unreachable!("a menu row is filled with one color");
        };
        (fill, style.border)
    }

    #[test]
    fn a_menu_row_has_no_border_and_its_focus_stands_out() {
        use button::Status::{Active, Hovered};
        for palette in ["light", "dark", "incognito_light", "incognito_dark"] {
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
