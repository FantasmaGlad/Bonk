// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::sync::atomic::Ordering;

use bonk_ui::browse::BrowseMessage;
use bonk_ui::event::Event;
use bonk_ui::model::{Effect, Message, Model, WriteState};
use bonk_ui::vault::VaultMessage;
use serde_json::{Value, json};

use super::*;
use crate::burner::Options;

pub(super) fn effects_out(
    model: &mut Model,
    effects: Vec<Effect>,
    draft: Option<Value>,
) -> Vec<Value> {
    let mut out = Vec::new();
    for effect in effects {
        match effect {
            Effect::Enumerate => {
                out.push(json!({"do": "enumerate", "burner": drafted_burner(model)}));
            }
            Effect::LoadCatalog { .. } => out.push(json!({"do": "catalog"})),
            Effect::PickImage => out.push(json!({"do": "pick"})),
            Effect::SaveSetting { key, value } => {
                out.push(json!({"do": "save_setting", "key": key, "value": value}));
            }
            Effect::Relaunch { key, value } => {
                out.push(json!({"do": "relaunch", "key": key, "value": value}));
            }
            Effect::DetectTor | Effect::InspectImage(_) => {
                let more = in_rust(model, effect);
                out.extend(effects_out(model, more, None));
            }
            Effect::CancelWrite(_) => CANCEL.store(true, Ordering::SeqCst),
            Effect::StartWrite(_) => out.extend(write_out(model, draft.clone())),
            Effect::RunVault(args) => {
                CANCEL.store(false, Ordering::SeqCst);
                let _ = model.update(Message::Vault(VaultMessage::Event(Event::Started(0))));
                out.extend(vault_effect(model, &args));
            }
            Effect::PickVaultIso => out.push(json!({"do": "vault_pick"})),
            Effect::ListKept | Effect::RemoveKept(_) => {}
            Effect::OpenLink(url) => out.push(json!({"do": "open_link", "url": url})),
            Effect::RunDownload(args) => {
                CANCEL.store(false, Ordering::SeqCst);
                let _ = model.update(Message::Browse(BrowseMessage::DownloadEvent(
                    Event::Started(0),
                )));
                out.extend(crate::browse::download::effect(model, &args));
            }
            Effect::Copy(_) | Effect::ScrollList(_) | Effect::ScrollMenu(_) | Effect::Exit => {}
            Effect::TestProxy(_) | Effect::SaveProxy(_) | Effect::PauseProxy(_) => {
                out.extend(proxy_out(model, effect));
            }
        }
    }
    out
}

fn drafted_burner(model: &Model) -> Option<&str> {
    let WriteState::Draft { disk_id, .. } = &model.write else {
        return None;
    };
    model.drive(disk_id).map(|drive| drive.path.as_str())
}

fn write_out(model: &mut Model, draft: Option<Value>) -> Option<Value> {
    CANCEL.store(false, Ordering::SeqCst);
    let _ = model.update(Message::Write(Event::Started(0)));
    draft
}

fn proxy_out(model: &mut Model, effect: Effect) -> Vec<Value> {
    let (task, more) = crate::proxy::effect(model, effect);
    task.into_iter()
        .chain(effects_out(model, more, None))
        .collect()
}

fn in_rust(model: &mut Model, effect: Effect) -> Vec<Effect> {
    let message = match effect {
        Effect::DetectTor => Message::TorDetected(bonk_net::tor::detect()),
        Effect::InspectImage(image) => {
            let report =
                bonk_ops::job::inspect(std::path::Path::new(&image), &crate::vault::families())
                    .ok()
                    .and_then(|inspection| serde_json::to_value(inspection).ok());
            Message::Inspected(image, report)
        }
        _ => return Vec::new(),
    };
    model.update(message)
}

fn vault_effect(model: &Model, args: &[String]) -> Option<Value> {
    let action = args.get(1)?.as_str();
    let disk_id = args.get(2)?;
    let device = model
        .disks
        .iter()
        .find(|disk| &disk.id == disk_id)
        .map(|disk| disk.path.clone());
    let iso = (action == "add").then(|| args.get(3)).flatten();
    Some(json!({
        "do": "vault",
        "action": action,
        "disk_id": disk_id,
        "device": device,
        "iso": iso,
    }))
}

pub(super) fn draft_of(model: &Model) -> Option<Value> {
    let WriteState::Draft {
        disk_id,
        image,
        hash,
        raw,
        mbr,
        ..
    } = &model.write
    else {
        return None;
    };
    if let Some(drive) = model.drive(disk_id) {
        return Some(json!({
            "do": "burn",
            "drive_id": disk_id,
            "device": drive.path,
            "image": image.trim(),
            "hash": hash.trim(),
            "options": Options::from(model.burn.choice().ok()?),
            "size_bytes": model.catalog.signed_size(image.trim()),
        }));
    }
    let device = model
        .disks
        .iter()
        .find(|disk| &disk.id == disk_id)
        .map(|disk| disk.path.clone());
    Some(json!({
        "do": "write",
        "disk_id": disk_id,
        "device": device,
        "image": image.trim(),
        "hash": hash.trim(),
        "raw": *raw || model.writes_anyway(),
        "mbr": mbr,
        "hybrid": model.catalog.hybrid_of(image.trim()),
        "size_bytes": model.catalog.signed_size(image.trim()),
    }))
}
