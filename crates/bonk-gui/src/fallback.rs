/// Relaunches with software rendering when `open` panics and the fallback is allowed; both steps are injected
/// so the Xvfb test reaches it, and an ordinary window error is never retried.
pub(crate) fn run_with_fallback(
    open: impl FnOnce() -> Result<(), String> + std::panic::UnwindSafe,
    can_fall_back: bool,
    relaunch: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    match catching_panics(open) {
        Ok(result) => result,
        Err(message) if can_fall_back => {
            // A driver's refusal can run to pages of shader source: the first line names it.
            log::warn!(
                target: "bonk::gui", reason = message.lines().next().unwrap_or_default();
                "window panicked, restarting with the software renderer"
            );
            log::debug!(target: "bonk::gui", reason = message.as_str(); "window panic in full");
            relaunch()
        }
        Err(message) => Err(message),
    }
}

/// Set on the process relaunched with software rendering: it does not relaunch itself.
const FALLBACK_MARKER: &str = "BONK_RENDER_FALLBACK";

pub(crate) fn fallback_allowed(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    var("ICED_BACKEND").is_none() && var(FALLBACK_MARKER).is_none()
}

/// wgpu treats some driver errors as fatal (panic on the main thread) instead of letting Iced switch to
/// software rendering: under a virtual display, some VMs or an incomplete driver, the surface cannot be
/// configured.
fn catching_panics(
    open: impl FnOnce() -> Result<(), String> + std::panic::UnwindSafe,
) -> Result<Result<(), String>, String> {
    let previous = std::panic::take_hook();
    // Logged, not printed: it would duplicate the fallback, or be repeated in the final error if no fallback
    // is possible.
    std::panic::set_hook(Box::new(|info| {
        log::debug!(target: "bonk::gui", "panic in the window: {info}");
    }));
    let outcome = std::panic::catch_unwind(open);
    std::panic::set_hook(previous);
    outcome.map_err(|payload| panic_message(payload.as_ref()))
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic without a message".to_owned())
}

/// Same arguments, software renderer (`tiny-skia`), waits for it. A new process rather than a variable set
/// here: changing the environment of a process that already has threads is unsafe, and the renderer state
/// that just panicked is not reusable.
pub(crate) fn relaunch_with_software_renderer() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("fallback impossible: {e}"))?;
    let status = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env("ICED_BACKEND", "tiny-skia")
        .env(FALLBACK_MARKER, "1")
        .status()
        .map_err(|e| format!("fallback impossible: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("the software renderer failed too ({status})"))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::ffi::OsString;

    use super::*;

    #[test]
    fn opening_window_restarts_nothing() {
        let relaunches = Cell::new(0);
        let result = run_with_fallback(
            || Ok(()),
            true,
            || {
                relaunches.set(relaunches.get() + 1);
                Ok(())
            },
        );
        assert_eq!(result, Ok(()));
        assert_eq!(relaunches.get(), 0);
    }

    #[test]
    fn ordinary_error_is_not_replayed_in_software() {
        let relaunches = Cell::new(0);
        let result = run_with_fallback(
            || Err("no renderer".to_owned()),
            true,
            || {
                relaunches.set(relaunches.get() + 1);
                Ok(())
            },
        );
        assert_eq!(result, Err("no renderer".to_owned()));
        assert_eq!(relaunches.get(), 0);
    }

    #[test]
    fn panic_restarts_once_in_software() {
        let relaunches = Cell::new(0);
        let result = run_with_fallback(
            || panic!("wgpu error: Invalid surface"),
            true,
            || {
                relaunches.set(relaunches.get() + 1);
                Ok(())
            },
        );
        assert_eq!(result, Ok(()));
        assert_eq!(relaunches.get(), 1);
    }

    #[test]
    fn software_rendering_failure_is_returned_as_is() {
        let result = run_with_fallback(
            || panic!("wgpu error"),
            true,
            || Err("the software renderer failed too".to_owned()),
        );
        assert_eq!(result, Err("the software renderer failed too".to_owned()));
    }

    #[test]
    fn without_an_allowed_fallback_the_panic_becomes_the_error() {
        let relaunches = Cell::new(0);
        let result = run_with_fallback(
            || panic!("wgpu error: Invalid surface"),
            false,
            || {
                relaunches.set(relaunches.get() + 1);
                Ok(())
            },
        );
        assert_eq!(result, Err("wgpu error: Invalid surface".to_owned()));
        assert_eq!(relaunches.get(), 0);
    }

    #[test]
    fn software_fallback_is_allowed_once_and_without_a_user_choice() {
        let env = |defined: &'static [&'static str]| {
            move |name: &str| defined.contains(&name).then(|| OsString::from("x"))
        };
        assert!(fallback_allowed(env(&[])));
        assert!(!fallback_allowed(env(&["ICED_BACKEND"])));
        assert!(!fallback_allowed(env(&[FALLBACK_MARKER])));
    }

    #[test]
    fn panic_message_from_each_payload() {
        let text: Box<dyn std::any::Any + Send> = Box::new("wgpu error");
        let string: Box<dyn std::any::Any + Send> = Box::new(String::from("invalid surface"));
        let other: Box<dyn std::any::Any + Send> = Box::new(42_u8);
        assert_eq!(panic_message(text.as_ref()), "wgpu error");
        assert_eq!(panic_message(string.as_ref()), "invalid surface");
        assert_eq!(panic_message(other.as_ref()), "panic without a message");
    }

    #[test]
    fn rendering_panic_becomes_an_error() {
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let capture = std::panic::catch_unwind(|| panic!("wgpu error: Invalid surface"));
        std::panic::set_hook(previous_hook);
        let message = capture.map_err(|p| panic_message(p.as_ref()));
        assert_eq!(message, Err("wgpu error: Invalid surface".to_owned()));
    }
}
