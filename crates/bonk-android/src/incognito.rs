use bonk_ui::incognito::TOR_PROJECT;
use bonk_ui::model::{Message, Model};
use serde_json::{Value, json};

pub(crate) fn state(model: &Model) -> Value {
    if model.offline {
        return Value::Null;
    }
    json!({
        "available": model.tor.is_some() || model.use_tor,
        "on": model.incognito(),
        "label": model.incognito_label(),
        "link": TOR_PROJECT.trim_start_matches("https://www.").trim_end_matches('/'),
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route<'a> {
    Closed(&'static str),
    Through(&'a str),
    Direct,
}

/// Every request of the app goes the way the screen shows: closed offline or while Tor is awaited.
pub(crate) fn route(model: &Model) -> Route<'_> {
    if model.offline {
        return Route::Closed("offline");
    }
    if model.tor_awaited() {
        return Route::Closed("waiting for Tor");
    }
    model.proxy().map_or(Route::Direct, Route::Through)
}

pub(crate) fn install_route(model: &Model) {
    match route(model) {
        Route::Closed(reason) => bonk_net::block(reason),
        Route::Through(address) => match bonk_net::ProxyAddress::parse(address) {
            Ok(address) if bonk_net::route_through(&address).is_ok() => {}
            _ => bonk_net::block("Tor address refused"),
        },
        Route::Direct => bonk_net::route_direct(),
    }
}

pub(crate) fn message_of(input: &Value, model: &Model) -> Option<Message> {
    Some(match input["type"].as_str()? {
        "incognito" => Message::ToggleTor(!model.use_tor),
        "tor_project" => Message::OpenTorProject,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORBOT: &str = "socks5h://127.0.0.1:9050";

    #[test]
    fn the_route_follows_offline_incognito_and_tor() {
        let mut model = Model::default();
        assert_eq!(route(&model), Route::Direct);
        model.use_tor = true;
        assert_eq!(route(&model), Route::Closed("waiting for Tor"));
        let _ = model.update(Message::TorDetected(Some(ORBOT.to_owned())));
        assert_eq!(route(&model), Route::Through(ORBOT));
        model.offline = true;
        assert_eq!(route(&model), Route::Closed("offline"));
    }

    #[test]
    fn without_tor_the_button_is_inactive_and_gives_the_link() {
        let model = Model::default();
        let shown = state(&model);
        assert_eq!(shown["available"], false);
        assert_eq!(shown["link"], "torproject.org");
        assert_eq!(model.proxy(), None);
    }

    fn touch(model: &mut Model) {
        if let Some(message) = message_of(&json!({"type": "incognito"}), model) {
            let _ = model.update(message);
        }
    }

    #[test]
    fn button_toggles_tor_and_the_proxy_follows() {
        let mut model = Model::default();
        let _ = model.update(Message::TorDetected(Some(ORBOT.to_owned())));
        touch(&mut model);
        assert_eq!(state(&model)["on"], true);
        assert_eq!(model.proxy(), Some(ORBOT));
        touch(&mut model);
        assert_eq!(model.proxy(), None);
    }

    #[test]
    fn offline_the_button_disappears() {
        let model = Model {
            offline: true,
            ..Model::default()
        };
        assert_eq!(state(&model), Value::Null);
    }
}
