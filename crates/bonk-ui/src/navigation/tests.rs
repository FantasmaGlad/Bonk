// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Instant;

use bonk_hal::{Bus, Disk, DiskKind, Lang};

use crate::browse::{BrowseMessage, FilterKind, tests::debian};
use crate::catalog::{CatalogState, MenuKind};
use crate::event::{Event, Outcome, VaultDone};
use crate::model::{Effect, Effects, Focus, Message, Model, Nav, WRITE_DELAY, WriteState};
use crate::proxy::ProxyMessage;
use crate::settings::SettingsMessage;
use crate::vault::{VaultAction, VaultButton, VaultMessage, VaultState};

const KEY: &str = "usb-a";

fn disk(bus: Bus) -> Disk {
    Disk {
        id: KEY.to_owned(),
        path: "/dev/sdb".to_owned(),
        model: "Key".to_owned(),
        serial: None,
        size_bytes: 16_000_000_000,
        bus,
        kind: DiskKind::Physical,
        removable_flag: bus == Bus::Usb,
        logical_block_size: None,
        location: None,
        fs_type: None,
        holders: Vec::new(),
        partitions: Vec::new(),
    }
}

fn ready_on(bus: Bus) -> Model {
    let mut model = Model {
        lang: Lang::En,
        show_internal: true,
        catalog: CatalogState::Ready(vec![debian()]),
        ..Model::default()
    };
    let _ = model.update(Message::Loaded(Ok(vec![disk(bus)])));
    let _ = model.update(Message::Select(KEY.to_owned()));
    let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
    age(&mut model);
    model
}

fn age(model: &mut Model) {
    let past = Instant::now().checked_sub(WRITE_DELAY);
    if let (WriteState::Draft { chosen, .. }, Some(past)) = (&mut model.write, past) {
        *chosen = past;
    }
    if let (VaultState::Confirming { asked, .. }, Some(past)) = (&mut model.vault, past) {
        *asked = past;
    }
}

fn press(model: &mut Model, nav: Nav) -> Effects {
    model.update(Message::Nav(nav))
}

fn reach(model: &mut Model, focus: &Focus) {
    for _ in 0..model.focus_order().len() {
        if model.focus.as_ref() == Some(focus) {
            return;
        }
        assert_eq!(press(model, Nav::Next), []);
    }
    assert_eq!(model.focus.as_ref(), Some(focus));
}

fn answered(model: &mut Model, outcome: Outcome) {
    let _ = model.update(Message::Vault(VaultMessage::Event(Event::Finished(
        outcome,
    ))));
}

fn no_vault() -> Outcome {
    Outcome::Failed {
        code: Some("E7003".to_owned()),
        message: "no vault".to_owned(),
    }
}

#[test]
fn keys_alone_prepare_a_vault_behind_its_safe_buttons() {
    let mut model = ready_on(Bus::Usb);
    let on = |button| Some(Focus::Vault(button));
    reach(&mut model, &Focus::Vault(VaultButton::Open));
    assert_eq!(press(&mut model, Nav::Activate).len(), 1);
    answered(&mut model, no_vault());
    assert_eq!(model.focus, on(VaultButton::Close));
    let _ = press(&mut model, Nav::Previous);
    assert_eq!(model.focus, on(VaultButton::Prepare));
    let _ = press(&mut model, Nav::Activate);
    assert_eq!(model.focus, on(VaultButton::Back), "the safe one");
    age(&mut model);
    let _ = press(&mut model, Nav::Previous);
    let started = press(&mut model, Nav::Activate);
    assert!(
        matches!(&started[..], [Effect::RunVault(args)] if args[1] == "init"),
        "{started:?}"
    );
    assert_eq!(model.focus, on(VaultButton::Cancel));
    let _ = press(&mut model, Nav::Escape);
    let _ = press(&mut model, Nav::Escape);
    assert_eq!(model.focus, None);
    let _ = model.update(Message::Vault(VaultMessage::Event(Event::Started(7))));
    assert_eq!(model.focus, None, "only a new panel takes the focus");
    answered(&mut model, Outcome::Vault(VaultDone::Prepared));
    assert_eq!(model.focus, on(VaultButton::Back));
}

#[test]
fn keys_alone_close_a_vault_and_come_back_to_its_button() {
    let mut model = ready_on(Bus::Usb);
    reach(&mut model, &Focus::Vault(VaultButton::Open));
    let _ = press(&mut model, Nav::Activate);
    answered(&mut model, Outcome::Vault(VaultDone::Listed(Vec::new())));
    assert_eq!(model.focus, Some(Focus::Vault(VaultButton::Close)));
    let _ = press(&mut model, Nav::Activate);
    assert!(matches!(model.vault, VaultState::Closed));
    assert_eq!(model.focus, Some(Focus::Vault(VaultButton::Open)));
}

#[test]
fn two_enters_on_prepare_erase_nothing() {
    let mut model = ready_on(Bus::Usb);
    model.vault = VaultState::NotVault {
        disk_id: KEY.to_owned(),
    };
    reach(&mut model, &Focus::Vault(VaultButton::Prepare));
    let _ = press(&mut model, Nav::Activate);
    age(&mut model);
    let second = press(&mut model, Nav::Activate);
    assert!(
        !matches!(&second[..], [Effect::RunVault(args)] if args[1] != "list"),
        "{second:?}"
    );
}

#[test]
fn the_warning_of_an_internal_disk_keeps_the_focus_on_its_safe_button() {
    let asked = || {
        let mut model = ready_on(Bus::Sata);
        reach(&mut model, &Focus::Action);
        assert_eq!(press(&mut model, Nav::Activate), []);
        assert!(model.internal_to_confirm().is_some());
        assert_eq!(model.focus, Some(Focus::GiveUp));
        age(&mut model);
        model
    };
    for keys in [
        &[Nav::Activate][..],
        &[Nav::Escape],
        &[Nav::Next, Nav::Escape],
        &[Nav::Next, Nav::Next, Nav::Activate],
        &[Nav::Previous, Nav::Up, Nav::Activate],
    ] {
        let mut model = asked();
        for key in keys {
            assert_eq!(press(&mut model, *key), [], "{keys:?}");
        }
        assert!(model.internal_to_confirm().is_none(), "{keys:?}");
        assert!(matches!(model.write, WriteState::Draft { .. }), "{keys:?}");
        assert_eq!(model.focus, Some(Focus::Action));
    }
    let mut model = asked();
    let _ = press(&mut model, Nav::Next);
    assert_eq!(model.focus, Some(Focus::EraseInternal));
    let started = press(&mut model, Nav::Activate);
    assert!(matches!(started[..], [Effect::StartWrite(_)]));
}

#[test]
fn enter_erases_nothing_while_the_focus_is_hidden() {
    let erasing: [fn() -> Model; 3] = [
        || {
            let mut model = ready_on(Bus::Usb);
            model.focus = Some(Focus::Action);
            model
        },
        || {
            let mut model = ready_on(Bus::Sata);
            let _ = model.update(Message::StartWrite);
            model.focus = Some(Focus::EraseInternal);
            model
        },
        || {
            let mut model = ready_on(Bus::Usb);
            model.vault = VaultState::Confirming {
                disk_id: KEY.to_owned(),
                action: VaultAction::Prepare,
                iso: None,
                asked: Instant::now(),
            };
            model.focus = Some(Focus::Vault(VaultButton::Confirm));
            model
        },
    ];
    for erasing in erasing {
        let mut model = erasing();
        age(&mut model);
        let focus = model.focus.clone();
        assert_eq!(press(&mut model, Nav::Activate), [], "{focus:?}");
        assert_eq!(model.focus, focus);
        assert!(focus.is_some_and(|focus| model.shows_focus(&focus)));
        assert_eq!(
            press(&mut model, Nav::Activate).len(),
            1,
            "seen, then meant"
        );
    }
}

#[test]
fn the_focus_shows_for_the_keys_and_hides_for_the_pointer() {
    let mut model = ready_on(Bus::Usb);
    let details = Focus::Details;
    let _ = model.update(Message::ToggleDetails);
    assert!(model.focus == Some(Focus::Details) && !model.shows_focus(&details));
    for (key, shown) in [
        (Nav::Activate, false),
        (Nav::Next, true),
        (Nav::Previous, true),
        (Nav::Activate, true),
    ] {
        let _ = press(&mut model, key);
        assert_eq!(model.focus_shown, shown, "{key:?}");
    }
    assert!(model.shows_focus(&details));
    let _ = model.update(Message::Pointer);
    assert!(!model.shows_focus(&details));
    let _ = press(&mut model, Nav::Next);
    assert_eq!(model.focus, Some(Focus::Menu), "from where the click was");
}

#[test]
fn up_and_down_change_the_value_of_a_filter() {
    let mut model = ready_on(Bus::Usb);
    model.menu_open = true;
    let base = Focus::MenuFilter(MenuKind::Base);
    reach(&mut model, &base);
    for (key, expected) in [
        (Nav::Up, None),
        (Nav::Down, Some("debian")),
        (Nav::Down, Some("debian")),
        (Nav::Up, None),
    ] {
        let _ = press(&mut model, key);
        assert_eq!(model.menu_filter.base.as_deref(), expected, "{key:?}");
        assert_eq!(model.focus.as_ref(), Some(&base));
    }
    let _ = press(&mut model, Nav::Escape);
    assert!(!model.menu_open && model.focus == Some(Focus::Menu));

    let _ = model.update(Message::Browse(BrowseMessage::Open));
    let target = Focus::CatalogFilter(FilterKind::Support);
    reach(&mut model, &target);
    assert!(!model.browse.filter.whole);
    let _ = press(&mut model, Nav::Up);
    assert!(model.browse.filter.whole, "the whole list comes first");
    let _ = press(&mut model, Nav::Down);
    assert!(!model.browse.filter.whole);
    assert_eq!(model.focus, Some(target));
}

#[test]
fn keys_alone_give_up_or_confirm_the_removal_of_a_proxy() {
    let removing = || {
        let mut model = ready_on(Bus::Usb);
        model.proxy.saved = bonk_net::ProxyAddress::parse("http://195.0.2.1:8080")
            .map_or(bonk_net::ProxySetting::None, bonk_net::ProxySetting::Saved);
        let _ = model.update(Message::Settings(SettingsMessage::Open));
        reach(&mut model, &Focus::ProxyRemove);
        assert_eq!(press(&mut model, Nav::Activate), []);
        assert_eq!(model.focus, Some(Focus::ProxyKeep));
        model
    };
    let mut model = removing();
    assert_eq!(press(&mut model, Nav::Activate), []);
    assert!(!model.proxy.confirm_remove);
    assert_eq!(model.focus, Some(Focus::ProxyRemove));
    let mut model = removing();
    let _ = press(&mut model, Nav::Next);
    assert_eq!(press(&mut model, Nav::Activate), [Effect::SaveProxy(None)]);
    let _ = model.update(Message::Proxy(ProxyMessage::Saved(Ok(()))));
    assert!(model.focus.is_some_and(|focus| focus == Focus::ProxySave));
}

#[test]
fn a_button_says_copied_for_two_seconds() {
    let mut model = ready_on(Bus::Usb);
    assert_eq!(model.copy_button(), "Copy");
    let _ = model.update(Message::Copy);
    assert!(model.copy_button() == "Copied" && model.counts_down());
    let long_ago = Instant::now().checked_sub(crate::delay::COPIED);
    model.copied = long_ago;
    assert_eq!(model.copy_button(), "Copy");
    let _ = model.update(Message::Copy);
    assert_eq!(model.copy_button(), "Copied", "a second click starts again");
}
