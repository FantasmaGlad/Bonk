mod reach;
mod store;

use std::mem::discriminant;
use std::time::Duration;

use bonk_net::Secret;
use bonk_ui::model::{Effect, Message, Model};
use bonk_ui::proxy::ProxyMessage;
use serde_json::{Value, json};

pub(crate) use reach::tested;

pub(crate) fn start(files: &std::path::Path) {
    crate::screen::lock(&crate::screen::MODEL).proxy.saved = store::open(files);
}

fn actions() -> [(&'static str, ProxyMessage); 6] {
    [
        ("test", ProxyMessage::Test),
        ("save", ProxyMessage::Save),
        ("pause", ProxyMessage::TogglePause),
        ("remove", ProxyMessage::Remove),
        ("confirm_remove", ProxyMessage::ConfirmRemove),
        ("cancel_remove", ProxyMessage::CancelRemove),
    ]
}

fn action_of(message: &ProxyMessage) -> Option<&'static str> {
    actions()
        .into_iter()
        .find(|(_, known)| discriminant(known) == discriminant(message))
        .map(|(name, _)| name)
}

/// The proxy relay section of the settings page; the password typed is shown back to the field that holds it.
pub(crate) fn state(model: &Model) -> Value {
    let labels = model.proxy_labels();
    let buttons: Vec<Value> = model
        .proxy_buttons()
        .into_iter()
        .filter_map(|button| {
            let action = action_of(&button.message)?;
            Some(json!({"label": button.label, "action": action, "enabled": button.enabled}))
        })
        .collect();
    json!({
        "title": labels.title,
        "description": labels.description,
        "in_use": model.proxy_in_use(),
        "address": model.proxy.address,
        "user": model.proxy.user,
        "password": model.proxy.password.expose(),
        "address_hint": labels.address,
        "user_hint": labels.user,
        "password_hint": labels.password,
        "editable": model.proxy_editable(),
        "buttons": buttons,
        "notice": model.proxy_notice(),
        "status": model.proxy_status(),
    })
}

/// `{"type": "proxy", "action": ..., "value": ...}` from the settings page, or the outcome of a test.
pub(crate) fn message_of(input: &Value) -> Option<Message> {
    let value = || input["value"].as_str().map(str::to_owned);
    let message = match input["type"].as_str()? {
        "proxy_tested" => ProxyMessage::Tested(match input["ms"].as_u64() {
            Some(ms) => Ok(Duration::from_millis(ms)),
            None => Err(input["error"].as_str()?.to_owned()),
        }),
        _ => match input["action"].as_str()? {
            "address" => ProxyMessage::Address(value()?),
            "user" => ProxyMessage::User(value()?),
            "password" => ProxyMessage::Password(Secret::new(value()?)),
            action => actions().into_iter().find(|(name, _)| *name == action)?.1,
        },
    };
    Some(Message::Proxy(message))
}

/// A test needs a thread of the app; saving is a local file write, done at once.
pub(crate) fn effect(model: &mut Model, effect: Effect) -> (Option<Value>, Vec<Effect>) {
    let saved = match effect {
        Effect::TestProxy(route) => {
            reach::prepare(route);
            return (Some(json!({"do": "proxy_test"})), Vec::new());
        }
        Effect::SaveProxy(route) => store::save(route.as_ref()),
        Effect::PauseProxy(paused) => store::pause(paused),
        _ => return (None, Vec::new()),
    };
    (
        None,
        model.update(Message::Proxy(ProxyMessage::Saved(saved))),
    )
}
