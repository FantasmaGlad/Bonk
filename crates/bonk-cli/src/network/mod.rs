// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod check;

use bonk_net::{ProxyAddress, ProxySetting};
use bonk_ops::config_file::ProxyValue;

pub(crate) use check::{NetworkAction, run, schema};

use crate::config::Stored;
use crate::errors::Code;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route {
    Direct,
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

#[derive(Debug, Clone, Copy)]
pub(crate) struct Asked<'a> {
    pub(crate) address: Option<&'a str>,
    pub(crate) is_tor: bool,
}

pub(crate) fn open_route(
    asked: Asked<'_>,
    stored: &Result<Option<Stored>, String>,
    vars: &[(String, String)],
    install: bool,
    window: bool,
) -> Result<Route, (Code, String)> {
    if asked.is_tor && asked.address.is_none() {
        return Err((
            Code::InvalidArgument,
            "--proxy-is-tor needs --proxy".to_owned(),
        ));
    }
    let route = if window {
        for_window(asked.address, stored, vars)?
    } else {
        choose(asked.address, stored, vars)?
    };
    if install {
        match &route {
            Route::Direct | Route::Paused(_) => {}
            Route::Through(address, _) => {
                let through = if asked.is_tor {
                    bonk_net::route_through_tor
                } else {
                    bonk_net::route_through
                };
                through(address).map_err(|e| (Code::InvalidArgument, e.to_string()))?;
            }
            Route::Blocked(reason) => bonk_net::block(reason),
        }
    }
    Ok(route)
}

pub(crate) fn window_setting(route: &Route) -> ProxySetting {
    match route {
        Route::Direct => ProxySetting::None,
        Route::Paused(address) => ProxySetting::Paused(address.clone()),
        Route::Through(address, Origin::Variable) => ProxySetting::Variable(address.clone()),
        Route::Through(address, _) => ProxySetting::Saved(address.clone()),
        Route::Blocked(reason) => ProxySetting::Unusable(reason.clone()),
    }
}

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
        Ok(found) => Ok(found.as_ref().unwrap_or(&empty)),
        Err(reason) => Err(reason.as_str()),
    };
    let parse = |text: &str| {
        ProxyAddress::parse(text).map_err(|e| (Code::ConfigInvalid, format!("proxy setting: {e}")))
    };
    Ok(match bonk_ops::config_file::proxy_value(readable, vars) {
        ProxyValue::None => Route::Direct,
        ProxyValue::Variable(text) => Route::Through(parse(&text)?, Origin::Variable),
        ProxyValue::Saved { text, paused: true } => Route::Paused(parse(&text)?),
        ProxyValue::Saved {
            text,
            paused: false,
        } => Route::Through(parse(&text)?, Origin::File),
        ProxyValue::Unreadable(reason) => {
            Route::Blocked(format!("{reason}; repair it, or give a command --proxy"))
        }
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
                        .insert(crate::config::PROXY_PAUSED.to_owned(), "true".to_owned());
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
            ProxyAddress::parse(HTTP).ok().map(ProxySetting::Paused)
        );
        assert!(matches!(
            choose(None, &paused("http://h"), &[]),
            Err((Code::ConfigInvalid, _))
        ));
    }

    #[test]
    fn tor_is_never_named_without_its_address() {
        let asked = Asked {
            address: None,
            is_tor: true,
        };
        for window in [true, false] {
            let refused = open_route(asked, &Ok(None), &[], false, window);
            assert!(matches!(refused, Err((Code::InvalidArgument, _))));
        }
    }

    #[test]
    fn errors_never_repeat_the_password() {
        let refused = choose(Some("http://u:secret@h"), &Ok(None), &[]);
        assert!(refused.is_err_and(|(_, message)| !message.contains("secret")));
    }
}
