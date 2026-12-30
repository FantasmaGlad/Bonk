// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::process::ExitCode;

#[cfg(feature = "gui")]
fn opening(request: bonk_cli::WindowRequest) -> bonk_gui::Opening {
    let view = request.view;
    bonk_gui::Opening {
        view: bonk_gui::ViewOptions {
            show_internal: view.show_internal,
            allow_virtual: view.allow_virtual,
            show_all: view.show_all,
            offline: view.offline,
            incognito: view.incognito,
            notify: view.notify,
        },
        session_incognito: request.session_incognito,
        lang: view.lang,
        theme: bonk_gui::ThemeChoice::from_config(Some(view.theme)),
        image: request.image,
        proxy: request.proxy,
    }
}

#[cfg(feature = "gui")]
fn window(request: bonk_cli::WindowRequest) -> Result<(), String> {
    bonk_gui::run(opening(request))
}

fn main() -> ExitCode {
    #[cfg(feature = "gui")]
    let window = Some(window);
    #[cfg(not(feature = "gui"))]
    let window: Option<fn(bonk_cli::WindowRequest) -> Result<(), String>> = None;
    bonk_cli::run(std::env::args_os(), window)
}

#[cfg(all(test, feature = "gui"))]
mod tests {
    use super::*;

    #[test]
    fn the_window_receives_the_incognito_of_the_session() {
        for handed_over in [None, Some(true), Some(false)] {
            let request = bonk_cli::WindowRequest {
                session_incognito: handed_over,
                ..bonk_cli::WindowRequest::default()
            };
            assert_eq!(opening(request).session_incognito, handed_over);
        }
    }
}
