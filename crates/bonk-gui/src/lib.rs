mod app;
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
mod startup;
mod theme;
mod transfer;

pub use bonk_ui::command::{ViewOptions, WriteView, equivalent_commands};
pub use bonk_ui::settings::ThemeChoice;

use crate::app::Start;
use crate::fallback::{fallback_allowed, relaunch_with_software_renderer, run_with_fallback};
use crate::startup::{display_available, launch, system_theme};

pub fn run(
    initial: ViewOptions,
    lang: Option<bonk_hal::Lang>,
    theme: ThemeChoice,
    image: Option<String>,
    proxy: bonk_net::ProxySetting,
) -> Result<(), String> {
    // Iced panics without a display instead of returning an error: detect it first so Bonk falls back cleanly
    // to the command line (SSH, server).
    if !display_available(|name| std::env::var_os(name)) {
        return Err("no graphical display (neither WAYLAND_DISPLAY nor DISPLAY)".to_owned());
    }
    let dark = theme.is_dark(system_theme);
    run_with_fallback(
        move || {
            launch(Start {
                view: initial,
                lang,
                theme,
                dark,
                image,
                proxy,
            })
        },
        fallback_allowed(|name| std::env::var_os(name)),
        relaunch_with_software_renderer,
    )
}
