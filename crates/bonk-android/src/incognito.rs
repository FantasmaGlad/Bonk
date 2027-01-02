// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::atomic::{AtomicU64, Ordering};

use bonk_net::{ProxyAddress, ProxySetting};
use bonk_ui::model::{Message, Model};
use serde_json::{Value, json};

pub(crate) fn state(model: &Model) -> Value {
    if model.offline {
        return Value::Null;
    }
    let lock = model.incognito_lock();
    let closed = model.network_closed().then(|| model.incognito_label());
    json!({
        "available": (model.tor.is_some() || model.use_tor) && lock.is_none(),
        "on": model.incognito(),
        "label": model.incognito_label(),
        "note": lock.or(closed),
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

pub(crate) fn route(model: &Model) -> Route<'_> {
    if model.offline {
        return Route::Closed("offline");
    }
    if model.use_tor {
        return model
            .tor
            .as_deref()
            .map_or(Route::Closed("waiting for Tor"), Route::Tor);
    }
    match &model.proxy.saved {
        ProxySetting::Saved(address) | ProxySetting::Variable(address) => Route::Proxy(address),
        ProxySetting::Unusable(reason) => Route::Closed(reason),
        ProxySetting::None | ProxySetting::Paused(_) => Route::Direct,
    }
}

static STOPS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn stops() -> u64 {
    STOPS.load(Ordering::SeqCst)
}

pub(crate) fn follow_route(model: &mut Model) {
    install_route(model);
    model.leaving = bonk_net::leaving();
    if let Some(from) = model.to_stop().filter(|_| !model.transfer_running()) {
        STOPS.fetch_add(1, Ordering::SeqCst);
        bonk_net::stop(from);
    }
}

fn install_route(model: &Model) {
    match route(model) {
        Route::Closed(reason) => bonk_net::block(reason),
        Route::Tor(address) => match ProxyAddress::parse(address) {
            Ok(address) if bonk_net::route_through_tor(&address).is_ok() => {}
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
    fn during_a_transfer_the_button_waits_and_says_why() {
        let mut model = Model::default();
        let _ = model.update(Message::TorDetected(Some(ORBOT.to_owned())));
        assert_eq!(state(&model)["note"], Value::Null);
        model.browse.download = Some(bonk_ui::browse::DownloadState::Running {
            id: "debian-13".to_owned(),
            pid: None,
            step: None,
        });
        touch(&mut model);
        let shown = state(&model);
        assert_eq!(
            (&shown["available"], &shown["on"]),
            (&json!(false), &json!(false))
        );
        assert_eq!(
            shown["note"],
            "L'incognito pourra changer à la fin du transfert en cours."
        );
    }

    #[test]
    fn a_closed_network_says_what_it_waits_for() {
        let mut model = Model {
            use_tor: true,
            ..Model::default()
        };
        assert_eq!(state(&model)["note"], "Incognito : en attente de Tor");
        let _ = model.update(Message::TorDetected(Some(ORBOT.to_owned())));
        assert_eq!(state(&model)["note"], Value::Null);
        let _ = model.set_leaving(bonk_net::Leaving::OutsideTor);
        let shown = state(&model);
        assert_eq!(
            (&shown["on"], &shown["note"]),
            (
                &json!(false),
                &json!("Incognito : fermeture de ce qui passait hors de Tor")
            )
        );
        assert_eq!(route(&model), Route::Tor(ORBOT));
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
