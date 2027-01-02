// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use iced::Size;

use crate::app::{App, Start};
#[cfg(target_os = "macos")]
use crate::link_macos;
use crate::theme;

fn window_icon() -> Option<iced::window::Icon> {
    const SIDE: u32 = 64;
    let pixels = include_bytes!("../assets/bonk-64.rgba").to_vec();
    iced::window::icon::from_rgba(pixels, SIDE, SIDE).ok()
}

pub(crate) fn system_theme() -> Option<bool> {
    let dark = bonk_hal::appearance::system_prefers_dark();
    if dark.is_none() {
        log::info!(target: "bonk::gui", "system theme unknown: light");
    }
    dark
}

#[cfg(target_os = "linux")]
const APPLICATION_ID: &str = "bonk";

pub(crate) fn window_settings() -> iced::window::Settings {
    iced::window::Settings {
        icon: window_icon(),
        min_size: Some(Size::new(480.0, 480.0)),
        exit_on_close_request: !App::ASKS_BEFORE_CLOSING,
        #[cfg(target_os = "linux")]
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: APPLICATION_ID.to_owned(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    }
}

pub(crate) fn launch(start: Start) -> Result<(), String> {
    theme::choose(start.dark);
    #[cfg(target_os = "macos")]
    link_macos::listen();
    iced::application(move || App::new(start.clone()), App::update, App::view)
        .title("Bonk")
        .font(include_bytes!("../assets/fonts/FiraMono-Regular.ttf"))
        .default_font(iced::Font::with_name("Fira Sans"))
        .theme(App::theme)
        .subscription(App::subscription)
        .window(window_settings())
        .window_size(Size::new(960.0, 640.0))
        .centered()
        .run()
        .map_err(|error| error.to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn display_available(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"]
        .iter()
        .any(|name| var(name).is_some_and(|value| !value.is_empty()))
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub(crate) fn display_available(_var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    true
}

#[cfg(all(test, unix, not(target_os = "macos")))]
mod tests {
    use std::ffi::OsString;

    use super::display_available;

    fn with_vars(defined: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
        let defined: Vec<_> = defined.to_vec();
        move |name| {
            defined
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn display_recognized_by_its_variables() {
        assert!(display_available(with_vars(&[("DISPLAY", ":0")])));
        assert!(display_available(with_vars(&[(
            "WAYLAND_DISPLAY",
            "wayland-0"
        )])));
        assert!(display_available(with_vars(&[("WAYLAND_SOCKET", "3")])));
    }

    #[test]
    fn no_variable_or_empty_variable_means_no_display() {
        assert!(!display_available(with_vars(&[])));
        assert!(!display_available(with_vars(&[("DISPLAY", "")])));
    }
}

#[cfg(test)]
mod icon_tests {
    #[test]
    fn window_icon_is_valid() {
        assert!(super::window_icon().is_some());
    }
}

#[cfg(all(test, target_os = "linux"))]
mod application_id_tests {
    #[test]
    fn window_id_names_the_installed_desktop_file() {
        let desktop = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("bonk")
            .join("assets")
            .join(format!("{}.desktop", super::APPLICATION_ID));
        let text = std::fs::read_to_string(&desktop).unwrap_or_default();
        assert!(text.contains("Icon=bonk"), "{}", desktop.display());
    }
}
