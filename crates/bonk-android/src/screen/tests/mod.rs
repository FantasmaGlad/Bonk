// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::{Duration, Instant};

use bonk_core::write::Phase;
use bonk_hal::{Disk, Lang};
use bonk_ui::catalog::{CatalogState, ChoiceSource};
use bonk_ui::event::{Event, Outcome};
use bonk_ui::model::{Effect, Message, Model, WriteState};
use bonk_ui::vault::{VaultAction, VaultMessage, VaultState};
use serde_json::{Value, json};

use super::drives::*;
use super::effects::*;
use super::messages::*;
use super::state::vault_state;
use super::*;

mod burn;
mod disks;
mod download;
mod protocol;
mod running;
mod target;
mod tor;
mod vault;
mod write;

fn usb() -> Value {
    json!({"device": "/dev/bus/usb/001/002", "model": "UDisk", "serial": "S1", "size_bytes": 32_000_000_000_u64})
}

fn android() -> Model {
    Model {
        tor_source: bonk_ui::incognito::TorSource::ANDROID,
        one_task: true,
        ..Model::default()
    }
}

#[test]
fn the_model_of_the_app_does_one_task_at_a_time() {
    assert!(lock(&MODEL).one_task);
}

fn loaded() -> Model {
    let mut model = Model {
        auto_select: true,
        ..android()
    };
    let disks: Vec<Disk> = disk_of(&usb()).into_iter().collect();
    let _ = model.update(Message::Loaded(Ok(disks)));
    model
}

#[test]
fn link_picks_a_catalog_image_without_writing() {
    let mut model = loaded();
    let link = json!({"type": "open", "link": "bonk://install/debian-13-netinst-x86_64"});
    assert!(open_link(&mut model, &link).is_empty());
    assert_eq!(
        open_link(&mut Model::default(), &link),
        vec![Effect::LoadCatalog { proxy: None }]
    );
    assert_eq!(model.requested.as_deref(), Some("debian-13-netinst-x86_64"));
    assert!(matches!(model.write, WriteState::Draft { .. }));
    for refused in [
        json!({"type": "open", "link": "bonk://install/x?disk=usb-S1"}),
        json!({"type": "open", "link": "https://example.org/x.iso"}),
        json!({"type": "open"}),
        json!({"type": "tick", "link": "bonk://install/other"}),
    ] {
        assert!(open_link(&mut model, &refused).is_empty(), "{refused}");
        assert_eq!(model.requested.as_deref(), Some("debian-13-netinst-x86_64"));
    }
}

#[test]
fn poisoned_lock_is_recovered() {
    let state = std::sync::Arc::new(Mutex::new(1));
    let shared = std::sync::Arc::clone(&state);
    let _ = std::thread::spawn(move || {
        let _guard = shared.lock();
        panic!("panic during the update");
    })
    .join();
    assert!(state.is_poisoned());
    assert_eq!(*lock(&state), 1);
}

#[test]
fn state_says_the_chosen_language() {
    let mut model = loaded();
    model.lang = Lang::Fr;
    assert_eq!(state(&model)["lang"], "fr");
    let input = json!({"type": "settings", "action": "language", "value": "en"});
    let effects = model.update(message_of(&input, &model).unwrap_or(Message::Tick));
    assert_eq!(
        effects_out(&mut model, effects, None),
        [json!({"do": "relaunch", "key": "lang", "value": "en"})]
    );
    assert_eq!(state(&model)["lang"], "fr");
}
