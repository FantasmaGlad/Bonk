use bonk_net::ProxyAddress;

use crate::config::{self, Stored};
use crate::errors::Code;

#[derive(Debug, PartialEq, Eq)]
enum Route {
    Direct,
    Through(ProxyAddress),
    Blocked(String),
}

/// `install`: only the real process sets its route; tests run many commands in one process.
pub(crate) fn open_route(
    option: Option<&str>,
    stored: &Result<Option<Stored>, String>,
    vars: &[(String, String)],
    install: bool,
) -> Result<(), (Code, String)> {
    let route = choose(option, stored, vars)?;
    if !install {
        return Ok(());
    }
    match route {
        Route::Direct => {}
        Route::Through(address) => {
            bonk_net::route_through(&address).map_err(|e| (Code::InvalidArgument, e.to_string()))?
        }
        Route::Blocked(reason) => bonk_net::block(&reason),
    }
    Ok(())
}

/// A setting that cannot be read or honoured closes the network rather than letting traffic out directly.
fn choose(
    option: Option<&str>,
    stored: &Result<Option<Stored>, String>,
    vars: &[(String, String)],
) -> Result<Route, (Code, String)> {
    if let Some(text) = option {
        return ProxyAddress::parse(text)
            .map(Route::Through)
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
        (Some(address), _) => Route::Through(address),
        (None, Ok(_)) => Route::Direct,
        (None, Err(reason)) => Route::Blocked(format!(
            "configuration unreadable, so its proxy is unknown ({reason}); repair it or give --proxy"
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

    fn through(text: &str) -> Route {
        ProxyAddress::parse(text).map_or(Route::Direct, Route::Through)
    }

    #[test]
    fn option_then_variable_then_file_and_never_direct_by_mistake() {
        let variable = |value: &str| vec![("BONK_PROXY".to_owned(), value.to_owned())];
        let unreadable: Result<Option<Stored>, String> = Err("bad json".to_owned());
        for (option, stored, vars, expected) in [
            (None, Ok(None), vec![], Ok(Route::Direct)),
            (None, file(""), variable("  "), Ok(Route::Direct)),
            (Some(HTTP), file(SOCKS), variable(SOCKS), Ok(through(HTTP))),
            (None, file(HTTP), variable(SOCKS), Ok(through(SOCKS))),
            (None, file(HTTP), vec![], Ok(through(HTTP))),
            (None, unreadable.clone(), variable(HTTP), Ok(through(HTTP))),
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
        let blocked = choose(None, &unreadable, &[]);
        assert!(matches!(blocked, Ok(Route::Blocked(reason)) if reason.contains("bad json")));
    }

    #[test]
    fn errors_never_repeat_the_password() {
        let refused = choose(Some("http://u:secret@h"), &Ok(None), &[]);
        assert!(refused.is_err_and(|(_, message)| !message.contains("secret")));
    }
}
