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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub view: ViewOptions,
    pub session_incognito: Option<bool>,
    pub lang: Option<bonk_hal::Lang>,
    pub theme: ThemeChoice,
    pub image: Option<String>,
    pub proxy: bonk_net::ProxySetting,
}

impl Opening {
    fn started(self, dark: bool) -> Start {
        Start {
            session: Session::begin(self.session_incognito, self.view.incognito),
            view: self.view,
            lang: self.lang,
            theme: self.theme,
            dark,
            image: self.image,
            proxy: self.proxy,
        }
    }
}

pub fn run(opening: Opening) -> Result<(), String> {
    if !display_available(|name| std::env::var_os(name)) {
        return Err("no graphical display (neither WAYLAND_DISPLAY nor DISPLAY)".to_owned());
    }
    let dark = opening.theme.is_dark(system_theme);
    let start = opening.started(dark);
    let session = start.session.clone();
    let ended = run_with_fallback(
        move || launch(start),
        fallback_allowed(|name| std::env::var_os(name)),
        || relaunch_with_software_renderer(&session),
    );
    session.stop_reads();
    ended
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_in_the_session_it_receives() {
        for (handed_over, incognito) in [(None, true), (Some(false), false)] {
            let opening = Opening {
                view: ViewOptions {
                    incognito: true,
                    ..ViewOptions::default()
                },
                session_incognito: handed_over,
                lang: None,
                theme: ThemeChoice::Light,
                image: None,
                proxy: bonk_net::ProxySetting::None,
            };
            assert_eq!(opening.started(false).session.incognito(), incognito);
        }
    }
}
