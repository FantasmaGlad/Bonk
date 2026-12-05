mod check;

use bonk_net::ProxyAddress;

pub(crate) use check::{NetworkAction, run, schema};

use crate::config::{self, Stored};
use crate::errors::Code;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route {
    Direct,
    /// The saved proxy, kept unused: connections go direct.
    Paused(ProxyAddress),
    Through(ProxyAddress, Origin),
    Blocked(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    Option,
    Variable,
    File,
}

/// `install`: only the real process sets its route; tests run many commands in one process.
pub(crate) fn open_route(
    option: Option<&str>,
    stored: &Result<Option<Stored>, String>,
    vars: &[(String, String)],
    install: bool,
    window: bool,
) -> Result<Route, (Code, String)> {
    let route = if window {
        for_window(option, stored, vars)?
    } else {
        choose(option, stored, vars)?
    };
    if install {
        match &route {
            Route::Direct | Route::Paused(_) => {}
            Route::Through(address, _) => bonk_net::route_through(address)
                .map_err(|e| (Code::InvalidArgument, e.to_string()))?,
            Route::Blocked(reason) => bonk_net::block(reason),
        }
    }
    Ok(route)
}

/// The window shows the route its commands take and repairs only its own setting.
pub(crate) fn window_setting(route: &Route) -> bonk_net::ProxySetting {
    match route {
        Route::Direct => bonk_net::ProxySetting::None,
        Route::Paused(address) => bonk_net::ProxySetting::Paused(address.clone()),
        Route::Through(address, Origin::Variable) => {
            bonk_net::ProxySetting::Variable(address.clone())
        }
        Route::Through(address, _) => bonk_net::ProxySetting::Saved(address.clone()),
        Route::Blocked(reason) => bonk_net::ProxySetting::Unusable(reason.clone()),
    }
}

/// The window runs further `bonk` commands that never see `--proxy`, and it repairs its own setting: a refused
/// setting opens it with the network closed instead of failing.
fn for_window(
    option: Option<&str>,
    stored: &Result<Option<Stored>, String>,
    vars: &[(String, String)],
) -> Result<Route, (Code, String)> {
    if option.is_some() {
        return Err((
            Code::InvalidArgument,
            "--proxy does not reach the commands the window runs: set the proxy setting instead \
             (bonk config set proxy)"
                .to_owned(),
        ));
    }
    Ok(choose(None, stored, vars).unwrap_or_else(|(_, reason)| Route::Blocked(reason)))
}

/// A setting that cannot be read or honoured closes the network rather than letting traffic out directly.
fn choose(
    option: Option<&str>,
    stored: &Result<Option<Stored>, String>,
    vars: &[(String, String)],
) -> Result<Route, (Code, String)> {
    if let Some(text) = option {
        return ProxyAddress::parse(text)
            .map(|address| Route::Through(address, Origin::Option))
            .map_err(|e| (Code::InvalidArgument, format!("--proxy: {e}")));
    }
    let empty = Stored::default();
    let readable = match stored {
        Ok(found) => found.as_ref().unwrap_or(&empty),
        Err(_) => &empty,
    };
    let setting = config::proxy_setting(readable, vars)
        .map_err(|e| (Code::ConfigInvalid, format!("proxy setting: {e}")))?;
    Ok(match (setting, stored) {
        (Some((address, config::Origin::Environment)), _) => {
            Route::Through(address, Origin::Variable)
        }
        (Some((address, _)), _) if config::proxy_paused(readable, vars) => Route::Paused(address),
        (Some((address, _)), _) => Route::Through(address, Origin::File),
        (None, Ok(_)) => Route::Direct,
        (None, Err(reason)) => Route::Blocked(format!(
            "configuration unreadable, so its proxy is unknown ({reason}); repair it, or give a command --proxy"
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOCKS: &str = "socks5h://u:secret@127.0.0.1:9050";
    const HTTP: &str = "http://10.0.0.1:3128";

    fn file(proxy: &str) -> Result<Option<Stored>, String> {
        let mut stored = Stored::default();
        stored.values.insert("proxy".to_owned(), proxy.to_owned());
        Ok(Some(stored))
    }

    fn through(text: &str, origin: Origin) -> Route {
        ProxyAddress::parse(text).map_or(Route::Direct, |address| Route::Through(address, origin))
    }

    #[test]
    fn the_window_learns_where_its_proxy_comes_from() {
        use bonk_net::ProxySetting;
        let address = |text: &str| ProxyAddress::parse(text).ok();
        assert_eq!(window_setting(&Route::Direct), ProxySetting::None);
        assert_eq!(
            Some(window_setting(&through(HTTP, Origin::File))),
            address(HTTP).map(ProxySetting::Saved)
        );
        assert_eq!(
            Some(window_setting(&through(SOCKS, Origin::Variable))),
            address(SOCKS).map(ProxySetting::Variable)
        );
        assert_eq!(
            window_setting(&Route::Blocked("unreadable".to_owned())),
            ProxySetting::Unusable("unreadable".to_owned())
        );
    }

    #[test]
    fn option_then_variable_then_file_and_never_direct_by_mistake() {
        let variable = |value: &str| vec![("BONK_PROXY".to_owned(), value.to_owned())];
        let unreadable: Result<Option<Stored>, String> = Err("bad json".to_owned());
        for (option, stored, vars, expected) in [
            (None, Ok(None), vec![], Ok(Route::Direct)),
            (None, file(""), variable("  "), Ok(Route::Direct)),
            (
                Some(HTTP),
                file(SOCKS),
                variable(SOCKS),
                Ok(through(HTTP, Origin::Option)),
            ),
            (
                None,
                file(HTTP),
                variable(SOCKS),
                Ok(through(SOCKS, Origin::Variable)),
            ),
            (None, file(HTTP), vec![], Ok(through(HTTP, Origin::File))),
            (
                None,
                unreadable.clone(),
                variable(HTTP),
                Ok(through(HTTP, Origin::Variable)),
            ),
            (
                Some("socks5://h:1"),
                Ok(None),
                vec![],
                Err(Code::InvalidArgument),
            ),
            (None, file("http://h"), vec![], Err(Code::ConfigInvalid)),
            (
                None,
                file(HTTP),
                variable("socks4://h:1"),
                Err(Code::ConfigInvalid),
            ),
        ] {
            let chosen = choose(option, &stored, &vars).map_err(|(code, _)| code);
            assert_eq!(chosen, expected, "{option:?} {stored:?} {vars:?}");
        }
        let refused = for_window(None, &file("socks4://h:1"), &[]);
        assert!(
            matches!(refused, Ok(Route::Blocked(reason)) if reason.starts_with("proxy setting"))
        );
        let option = for_window(Some(HTTP), &Ok(None), &[]).map_err(|(code, _)| code);
        assert_eq!(option, Err(Code::InvalidArgument));
        assert_eq!(
            for_window(None, &file(HTTP), &[]),
            Ok(through(HTTP, Origin::File))
        );
        let blocked = choose(None, &unreadable, &[]);
        assert!(matches!(blocked, Ok(Route::Blocked(reason)) if reason.contains("bad json")));
    }

    #[test]
    fn a_paused_proxy_is_kept_but_only_the_saved_one_waits() {
        let paused = |proxy: &str| {
            file(proxy).map(|stored| {
                stored.map(|mut stored| {
                    stored
                        .values
                        .insert(config::PROXY_PAUSED.to_owned(), "true".to_owned());
                    stored
                })
            })
        };
        let address = |text: &str| ProxyAddress::parse(text).map_or(Route::Direct, Route::Paused);
        let variable = vec![("BONK_PROXY".to_owned(), SOCKS.to_owned())];
        let variable_pause = vec![("BONK_NETWORK_PROXY_PAUSED".to_owned(), "true".to_owned())];
        for (option, stored, vars, expected) in [
            (None, paused(HTTP), vec![], address(HTTP)),
            (None, file(HTTP), variable_pause, address(HTTP)),
            (
                None,
                paused(HTTP),
                variable,
                through(SOCKS, Origin::Variable),
            ),
            (
                Some(SOCKS),
                paused(HTTP),
                vec![],
                through(SOCKS, Origin::Option),
            ),
            (None, paused(""), vec![], Route::Direct),
        ] {
            assert_eq!(choose(option, &stored, &vars).ok(), Some(expected));
        }
        assert_eq!(
            Some(window_setting(&address(HTTP))),
            ProxyAddress::parse(HTTP)
                .ok()
                .map(bonk_net::ProxySetting::Paused)
        );
        assert!(matches!(
            choose(None, &paused("http://h"), &[]),
            Err((Code::ConfigInvalid, _))
        ));
    }

    #[test]
    fn errors_never_repeat_the_password() {
        let refused = choose(Some("http://u:secret@h"), &Ok(None), &[]);
        assert!(refused.is_err_and(|(_, message)| !message.contains("secret")));
    }
}
