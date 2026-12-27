// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::usb_id;
use bonk_ops::job::{DriveInfo, UsbBurner};
use bonk_ui::burn::BurnMessage;
use bonk_ui::burn::text as words;
use bonk_ui::model::Model;
use serde_json::{Value, json};

pub(super) fn burner_of(value: &Value) -> Option<DriveInfo> {
    let device = value["device"].as_str()?;
    let serial = value["serial"].as_str().filter(|serial| !serial.is_empty());
    let burner: UsbBurner = serde_json::from_value(value.clone()).ok()?;
    Some(burner.info(usb_id(device, serial), device.to_owned()))
}

pub(super) fn option_of(input: &Value) -> Option<BurnMessage> {
    let flag = || input["on"].as_bool();
    let typed = || input["value"].as_str().map(str::to_owned);
    Some(match input["type"].as_str()? {
        "erase" => BurnMessage::ToggleErase(flag()?),
        "test" => BurnMessage::ToggleTest(flag()?),
        "speed" => BurnMessage::Speed(typed()?),
        "copies" => BurnMessage::Copies(typed()?),
        "verify" => BurnMessage::ToggleVerify(flag()?),
        _ => return None,
    })
}

pub(crate) fn probed(burner: &UsbBurner) -> Value {
    let mut probe = serde_json::to_value(burner).unwrap_or_default();
    probe["optical"] = json!(true);
    probe
}

pub(super) fn burners_state(model: &Model) -> Value {
    let lang = model.lang;
    let drives = model.drives();
    if drives.is_empty() {
        return Value::Null;
    }
    let cards: Vec<Value> = drives
        .iter()
        .map(|drive| {
            let selected = model.selected.as_deref() == Some(drive.id.as_str());
            json!({
                "id": drive.id,
                "device": drive.path,
                "model": drive.model,
                "badge": words::badge(lang, drive),
                "facts": words::facts(lang, drive),
                "state": words::disc_line(lang, drive),
                "selected": selected,
                "details": if selected && model.details {
                    words::details(lang, drive)
                } else {
                    Vec::new()
                },
                "details_button": selected.then(|| bonk_ui::disk::details_button(lang, model.details)),
            })
        })
        .collect();
    json!({"heading": words::heading(lang), "cards": cards})
}
