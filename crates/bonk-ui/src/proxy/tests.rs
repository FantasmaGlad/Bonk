// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Duration;

use bonk_hal::Lang;
use bonk_net::{ProxyAddress, ProxySetting, Secret};

use super::*;
use crate::command::ViewOptions;
use crate::model::{Effect, Message, Model};

fn model() -> Model {
    Model::new(ViewOptions::default(), Lang::En).0
}

fn send(model: &mut Model, message: ProxyMessage) -> Effects {
    model.update(Message::Proxy(message))
}

fn saved(text: &str) -> ProxySetting {
    ProxyAddress::parse(text).map_or(ProxySetting::None, ProxySetting::Saved)
}

fn type_in(model: &mut Model, address: &str, user: &str, password: &str) {
    let _ = send(model, ProxyMessage::Address(address.to_owned()));
    let _ = send(model, ProxyMessage::User(user.to_owned()));
    let _ = send(model, ProxyMessage::Password(Secret::from(password)));
}

#[test]
fn a_pasted_address_is_split_and_socks5_becomes_socks5h() {
    let mut model = model();
    let _ = send(
        &mut model,
        ProxyMessage::Address("socks5://jean:p%40ss@[2001:db8::1]:1080".to_owned()),
    );
    assert_eq!(model.proxy.address, "socks5h://[2001:db8::1]:1080");
    assert_eq!(model.proxy.user, "jean");
    assert_eq!(model.proxy.password.expose(), "p@ss");
    assert_eq!(model.proxy.notice, Some(ProxyNotice::Socks5h));

    let mut model = self::model();
    let _ = send(
        &mut model,
        ProxyMessage::Address("https://u:pw@h:443".to_owned()),
    );
    assert_eq!(model.proxy.notice, Some(ProxyNotice::Split));
    assert_eq!(model.proxy.address, "https://h:443");
}

#[test]
fn saving_sends_the_composed_address_then_clears_the_form_and_reads_the_menu_again() {
    let mut model = model();
    type_in(&mut model, "http://195.0.2.1:8080", "jean dupont", "p@ss");
    let effects = send(&mut model, ProxyMessage::Save);
    let expected = Secret::from("http://jean%20dupont:p%40ss@195.0.2.1:8080");
    assert_eq!(effects, [Effect::SaveProxy(Some(expected))]);
    assert!(!model.proxy_editable(), "no second save while one runs");

    model.catalog = crate::catalog::CatalogState::Failed("closed".to_owned());
    let effects = send(&mut model, ProxyMessage::Saved(Ok(())));
    assert_eq!(effects, [Effect::LoadCatalog { proxy: None }]);
    assert_eq!(
        model.proxy.saved,
        saved("http://jean%20dupont:p%40ss@195.0.2.1:8080")
    );
    assert_eq!(model.proxy.status, ProxyStatus::Saved);
    assert!(model.proxy.address.is_empty() && model.proxy.password.is_empty());
    assert_eq!(model.route_line(), "Route: proxy http://195.0.2.1:8080");
    assert!(!model.proxy_in_use().contains("p@ss") && !model.proxy_in_use().contains("p%40ss"));
}

#[test]
fn a_refused_address_is_never_saved_nor_tested() {
    let mut model = model();
    for (address, user, password) in [
        ("socks4://h:1", "", ""),
        ("http://h", "", ""),
        ("http://h:1", "u\n", "x"),
    ] {
        type_in(&mut model, address, user, password);
        assert!(send(&mut model, ProxyMessage::Save).is_empty(), "{address}");
        assert!(
            matches!(model.proxy.status, ProxyStatus::Refused(_)),
            "{address}"
        );
        assert!(send(&mut model, ProxyMessage::Test).is_empty(), "{address}");
    }
    assert_eq!(model.proxy.saved, ProxySetting::None);
}

#[test]
fn the_test_takes_the_draft_or_else_the_route_in_use() {
    let mut model = model();
    assert!(
        !model.proxy_testable(),
        "nothing to test: direct is not a proxy test"
    );
    model.proxy.saved = saved("socks5h://127.0.0.1:9050");
    assert_eq!(
        send(&mut model, ProxyMessage::Test),
        [Effect::TestProxy(None)]
    );
    let _ = send(
        &mut model,
        ProxyMessage::Tested(Ok(Duration::from_millis(842))),
    );
    assert_eq!(
        model.proxy_status().as_deref(),
        Some("The proxy answers: catalog signature received in 842 ms.")
    );

    type_in(&mut model, "https://proxy.example:443", "", "");
    let route = Some(Secret::from("https://proxy.example:443"));
    assert_eq!(
        send(&mut model, ProxyMessage::Test),
        [Effect::TestProxy(route)]
    );
    let _ = send(
        &mut model,
        ProxyMessage::Tested(Err("unexpected end of file [E3010]".to_owned())),
    );
    assert!(matches!(model.proxy.status, ProxyStatus::Failed(_)));
}

#[test]
fn tor_and_offline_turn_the_test_off() {
    let mut model = model();
    model.proxy.saved = saved("http://h:1");
    model.use_tor = true;
    assert!(!model.proxy_testable());
    assert!(send(&mut model, ProxyMessage::Test).is_empty());
    assert!(model.proxy_status().is_some_and(|s| s.contains("Tor")));
    model.use_tor = false;
    model.offline = true;
    assert!(!model.proxy_testable());
    assert_eq!(model.route_line(), "Route: offline");
}

#[test]
fn removal_asks_first_and_a_variable_is_read_only() {
    let mut model = model();
    model.proxy.saved = saved("http://h:1");
    assert!(
        send(&mut model, ProxyMessage::ConfirmRemove).is_empty(),
        "never without asking"
    );
    let _ = send(&mut model, ProxyMessage::Remove);
    assert!(model.proxy.confirm_remove);
    assert_eq!(
        send(&mut model, ProxyMessage::ConfirmRemove),
        [Effect::SaveProxy(None)]
    );
    let _ = send(&mut model, ProxyMessage::Saved(Ok(())));
    assert_eq!(model.proxy.saved, ProxySetting::None);
    assert_eq!(model.route_line(), "Route: direct");

    let mut model = self::model();
    model.proxy.saved =
        ProxyAddress::parse("http://h:1").map_or(ProxySetting::None, ProxySetting::Variable);
    type_in(&mut model, "http://other:2", "", "");
    assert!(model.proxy.address.is_empty(), "the form stays shut");
    assert!(send(&mut model, ProxyMessage::Remove).is_empty());
    assert!(!model.proxy.confirm_remove);
}

#[test]
fn an_unusable_setting_can_be_replaced_or_removed() {
    let mut model = model();
    model.proxy.saved = ProxySetting::Unusable("proxy setting: unknown proxy scheme".to_owned());
    assert_eq!(
        model.route_line(),
        "Route: network closed, proxy setting to repair"
    );
    assert!(model.proxy_removable());
    type_in(&mut model, "socks5h://127.0.0.1:9150", "", "");
    assert!(matches!(
        &send(&mut model, ProxyMessage::Save)[..],
        [Effect::SaveProxy(Some(_))]
    ));
}

#[test]
fn a_failed_save_keeps_the_previous_setting() {
    let mut model = model();
    model.proxy.saved = saved("http://h:1");
    type_in(&mut model, "http://other:2", "", "");
    let _ = send(&mut model, ProxyMessage::Save);
    let _ = send(
        &mut model,
        ProxyMessage::Saved(Err("configuration locked".to_owned())),
    );
    assert_eq!(model.proxy.saved, saved("http://h:1"));
    assert_eq!(
        model.proxy.status,
        ProxyStatus::Refused("configuration locked".to_owned())
    );
}

#[test]
fn pause_keeps_the_address_and_resume_routes_through_it_again() {
    let mut model = model();
    model.proxy.saved = saved("http://u:pw@195.0.2.1:8080");
    assert_eq!(model.proxy_pause_switch(), Some(true));
    assert_eq!(
        send(&mut model, ProxyMessage::TogglePause),
        [Effect::PauseProxy(true)]
    );
    model.catalog = crate::catalog::CatalogState::Failed("closed".to_owned());
    let effects = send(&mut model, ProxyMessage::Saved(Ok(())));
    assert_eq!(effects, [Effect::LoadCatalog { proxy: None }]);
    assert_eq!(model.proxy.status, ProxyStatus::Paused);
    assert_eq!(model.route_line(), "Route: direct, proxy paused");
    assert!(
        model
            .proxy_in_use()
            .starts_with("Paused: http://u:***@195.0.2.1:8080.")
    );
    assert!(model.proxy_removable());

    let tested = Some(Secret::from("http://u:pw@195.0.2.1:8080"));
    assert_eq!(
        send(&mut model, ProxyMessage::Test),
        [Effect::TestProxy(tested)],
        "a paused proxy is tested for itself, never the direct route"
    );
    let _ = send(
        &mut model,
        ProxyMessage::Tested(Ok(Duration::from_millis(5))),
    );

    assert_eq!(model.proxy_pause_switch(), Some(false));
    assert_eq!(
        send(&mut model, ProxyMessage::TogglePause),
        [Effect::PauseProxy(false)]
    );
    let _ = send(&mut model, ProxyMessage::Saved(Ok(())));
    assert_eq!(model.proxy.status, ProxyStatus::Resumed);
    assert_eq!(model.proxy.saved, saved("http://u:pw@195.0.2.1:8080"));
}

#[test]
fn only_a_saved_setting_can_pause() {
    let mut model = model();
    assert_eq!(model.proxy_pause_switch(), None);
    assert!(send(&mut model, ProxyMessage::TogglePause).is_empty());
    model.proxy.saved =
        ProxyAddress::parse("http://h:1").map_or(ProxySetting::None, ProxySetting::Variable);
    assert_eq!(model.proxy_pause_switch(), None);
    model.proxy.saved = ProxySetting::Unusable("unknown proxy scheme".to_owned());
    assert_eq!(model.proxy_pause_switch(), None);
}

const LOCAL_TOR: &str = "socks5h://127.0.0.1:9050";

#[test]
fn a_running_test_ends_before_incognito_is_announced() {
    let mut model = model();
    let _ = model.update(Message::TorDetected(Some(LOCAL_TOR.to_owned())));
    model.proxy.saved = saved("http://h:1");
    let _ = send(&mut model, ProxyMessage::Test);
    let _ = model.update(Message::ToggleTor(true));
    assert!(!model.incognito(), "the test still goes through the proxy");
    assert!(model.closing_outside_tor() && !model.proxy_testable());
    let _ = send(&mut model, ProxyMessage::Tested(Err("cut".to_owned())));
    assert!(model.incognito());
}

#[test]
fn a_proxy_change_while_tor_is_awaited_reads_nothing_directly() {
    let mut model = model();
    model.use_tor = true;
    model.proxy.saved = saved("http://h:1");
    model.catalog = crate::catalog::CatalogState::Ready(Vec::new());
    let _ = send(&mut model, ProxyMessage::TogglePause);
    let effects = send(&mut model, ProxyMessage::Saved(Ok(())));
    assert!(effects.is_empty(), "{effects:?}");
}

#[test]
fn a_test_stopped_by_bonk_says_nothing() {
    let killed = || ProxyMessage::Tested(Err("signal: 9 (SIGKILL)".to_owned()));
    let offline = |on| Message::Settings(crate::settings::SettingsMessage::Offline(on));
    for (back_online, end) in [(false, killed()), (true, ProxyMessage::Stopped)] {
        let mut model = model();
        model.proxy.saved = saved("http://h:1");
        let _ = send(&mut model, ProxyMessage::Test);
        let _ = model.update(offline(true));
        if back_online {
            let _ = model.update(offline(false));
        }
        let _ = send(&mut model, end);
        assert_eq!(model.proxy_status(), None);
        let _ = send(&mut model, killed());
        assert_eq!(
            model.proxy_status(),
            None,
            "a second end counts for nothing"
        );
    }
}
