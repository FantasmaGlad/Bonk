// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod app;
mod exits;
mod fallback;
#[cfg(target_os = "macos")]
mod link_macos;
#[cfg(not(target_os = "macos"))]
mod link_macos {
    pub(crate) fn take() -> Vec<String> {
        Vec::new()
    }
}
mod locale;
mod session;
mod startup;
mod theme;
mod transfer;

pub use bonk_ui::command::{ViewOptions, WriteView, equivalent_commands};
pub use bonk_ui::settings::ThemeChoice;

use crate::app::Start;
use crate::fallback::{fallback_allowed, relaunch_with_software_renderer, run_with_fallback};
use crate::session::Session;
use crate::startup::{display_available, launch, system_theme};

pub fn run(
    initial: ViewOptions,
    session_incognito: Option<bool>,
    lang: Option<bonk_hal::Lang>,
    theme: ThemeChoice,
    image: Option<String>,
    proxy: bonk_net::ProxySetting,
) -> Result<(), String> {
    if !display_available(|name| std::env::var_os(name)) {
        return Err("no graphical display (neither WAYLAND_DISPLAY nor DISPLAY)".to_owned());
    }
    let dark = theme.is_dark(system_theme);
    let session = Session::begin(session_incognito, initial.incognito);
    let kept = session.clone();
    let ended = run_with_fallback(
        move || {
            launch(Start {
                view: initial,
                lang,
                theme,
                dark,
                image,
                proxy,
                session,
            })
        },
        fallback_allowed(|name| std::env::var_os(name)),
        || relaunch_with_software_renderer(&kept),
    );
    kept.outside_tor.stop();
    ended
}
