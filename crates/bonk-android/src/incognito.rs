use bonk_net::{ProxyAddress, ProxySetting};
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
        "link": model.tor_source.shown,
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route<'a> {
    Closed(&'a str),
    Tor(&'a str),
    Proxy(&'a ProxyAddress),
    Direct,
}

/// Every request of the app goes the way the screen shows: closed offline or while Tor is awaited, then Tor,
/// then the saved proxy; a setting that cannot be honoured closes the network.
pub(crate) fn route(model: &Model) -> Route<'_> {
    if model.offline {
        return Route::Closed("offline");
    }
    if model.tor_awaited() {
        return Route::Closed("waiting for Tor");
    }
    if let Some(tor) = model.proxy() {
        return Route::Tor(tor);
    }
    match &model.proxy.saved {
        ProxySetting::Saved(address) | ProxySetting::Variable(address) => Route::Proxy(address),
        ProxySetting::Unusable(reason) => Route::Closed(reason),
        ProxySetting::None | ProxySetting::Paused(_) => Route::Direct,
    }
}

pub(crate) fn install_route(model: &Model) {
    match route(model) {
        Route::Closed(reason) => bonk_net::block(reason),
        Route::Tor(address) => match ProxyAddress::parse(address) {
            Ok(address) if bonk_net::route_through(&address).is_ok() => {}
            _ => bonk_net::block("Tor address refused"),
        },
        Route::Proxy(address) => {
            if bonk_net::route_through(address).is_err() {
                bonk_net::block("proxy address refused");
            }
        }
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
    fn the_route_follows_offline_incognito_tor_and_the_saved_proxy()
    -> Result<(), bonk_net::ProxyError> {
        let saved = ProxyAddress::parse("http://u:secret@10.0.0.1:3128")?;
        let mut model = Model::default();
        assert_eq!(route(&model), Route::Direct);
        model.proxy.saved = ProxySetting::Saved(saved.clone());
        assert_eq!(route(&model), Route::Proxy(&saved));
        model.proxy.saved = ProxySetting::Paused(saved.clone());
        assert_eq!(route(&model), Route::Direct);
        model.proxy.saved = ProxySetting::Unusable("proxy setting: refused".to_owned());
        assert_eq!(route(&model), Route::Closed("proxy setting: refused"));
        model.proxy.saved = ProxySetting::Saved(saved);
        model.use_tor = true;
        assert_eq!(route(&model), Route::Closed("waiting for Tor"));
        let _ = model.update(Message::TorDetected(Some(ORBOT.to_owned())));
        assert_eq!(route(&model), Route::Tor(ORBOT));
        model.offline = true;
        assert_eq!(route(&model), Route::Closed("offline"));
        Ok(())
    }

    #[test]
    fn without_tor_the_button_is_inactive_and_points_to_orbot() {
        let model = Model {
            tor_source: bonk_ui::incognito::TorSource::ANDROID,
            ..Model::default()
        };
        let shown = state(&model);
        assert_eq!(shown["available"], false);
        assert_eq!(shown["link"], "orbot.app");
        assert_eq!(
            shown["label"],
            "Incognito : aucun Tor en marche. Lancez Orbot."
        );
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
