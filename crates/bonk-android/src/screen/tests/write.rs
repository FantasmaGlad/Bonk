// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

#[test]
fn button_waits_for_the_image_and_the_three_seconds() {
    let mut model = loaded();
    assert_eq!(state(&model)["panel"]["enabled"], false);
    let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
    assert_eq!(
        state(&model)["panel"]["enabled"],
        false,
        "cooling-off delay"
    );
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen = Instant::now()
            .checked_sub(Duration::from_secs(4))
            .unwrap_or(*chosen);
    }
    assert_eq!(state(&model)["panel"]["enabled"], true);
}

#[test]
fn start_asks_kotlin_to_write_with_the_draft() {
    let mut model = loaded();
    let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen = Instant::now()
            .checked_sub(Duration::from_secs(4))
            .unwrap_or(*chosen);
    }
    let draft = draft_of(&model);
    let effects = model.update(Message::StartWrite);
    let out = effects_out(&mut model, effects, draft);
    assert_eq!(out[0]["do"], "write");
    assert_eq!(out[0]["device"], "/dev/bus/usb/001/002");
    assert_eq!(out[0]["hybrid"], false);
    assert!(matches!(model.write, WriteState::Running { .. }));
}

#[test]
fn a_running_vault_action_holds_the_write_back() {
    let mut model = loaded();
    let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen = Instant::now()
            .checked_sub(Duration::from_secs(4))
            .unwrap_or(*chosen);
    }
    model.vault = VaultState::Busy {
        disk_id: "usb-other".to_owned(),
        action: VaultAction::List,
        pid: None,
        phase: None,
        done: 0,
        total: None,
        rate: 0.0,
    };
    assert_eq!(state(&model)["panel"]["enabled"], false);
    assert!(model.update(Message::StartWrite).is_empty());
    assert!(matches!(model.write, WriteState::Draft { .. }));
}

#[test]
fn offline_an_address_never_enables_the_button() {
    let mut model = loaded();
    model.offline = true;
    let _ = model.update(Message::ImageInput("https://example.org/a.iso".to_owned()));
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen = Instant::now()
            .checked_sub(Duration::from_secs(4))
            .unwrap_or(*chosen);
    }
    assert_eq!(state(&model)["panel"]["enabled"], false);
}

#[test]
fn app_failure_carries_its_code() -> Result<(), Box<dyn std::error::Error>> {
    let mut model = loaded();
    let _ = model.update(Message::ImageInput("/x.iso".to_owned()));
    if let WriteState::Draft { chosen, .. } = &mut model.write {
        *chosen = Instant::now()
            .checked_sub(Duration::from_secs(4))
            .unwrap_or(*chosen);
    }
    let _ = model.update(Message::StartWrite);
    let _ = model.update(Message::Write(Event::Started(0)));
    let failed = json!({"type": "failed", "code": "E4003", "message": "cancelled"});
    let message = message_of(&failed, &model).ok_or("message refused")?;
    let _ = model.update(message);
    let report = state(&model)["panel"]["report"].clone();
    assert_eq!(report["title"], "ARRÊTÉ à votre demande.");
    assert_eq!(report["state"], "Le disque n'a pas été modifié.");
    assert_eq!(report["details"], json!(["Cancelled [E4003]"]));
    Ok(())
}

fn nixos_catalog() -> CatalogState {
    use bonk_ui::catalog::{Choice, System};
    CatalogState::Ready(vec![System {
        id: "nixos".to_owned(),
        name: "NixOS".to_owned(),
        uses: Vec::new(),
        base: None,
        icon: None,
        not_affiliated_with: None,
        choices: vec![Choice {
            id: "nixos-aarch64".to_owned(),
            name: "NixOS".to_owned(),
            version: "25.11".to_owned(),
            channel: bonk_catalog::manifest::Channel::Stable,
            edition: None,
            label: "25.11".to_owned(),
            end_of_life: false,
            note: None,
            source: ChoiceSource::Download {
                url: "https://n/nixos.iso".to_owned(),
                sha256: "ab".to_owned(),
                size_bytes: 3_000_000_000,
                file_name: None,
                hybrid: true,
            },
            desktop: None,
            media: "usb".to_owned(),
            arch: "aarch64".to_owned(),
            boot: None,
            routes: bonk_catalog::search::Routes {
                drive: true,
                vault: true,
                disc: true,
                size_bytes: None,
            },
        }],
    }])
}

fn draft_for(address: &str) -> Option<Value> {
    let mut model = loaded();
    model.catalog = nixos_catalog();
    let _ = model.update(Message::ImageInput(address.to_owned()));
    draft_of(&model)
}

#[test]
fn hybrid_catalog_image_tells_kotlin() {
    assert_eq!(
        draft_for("https://n/nixos.iso").map(|draft| draft["hybrid"].clone()),
        Some(json!(true))
    );
}

#[test]
fn only_a_catalog_address_carries_a_signed_size() {
    assert_eq!(
        draft_for("https://n/nixos.iso").map(|draft| draft["size_bytes"].clone()),
        Some(json!(3_000_000_000_u64))
    );
    assert_eq!(
        draft_for("https://elsewhere/nixos.iso").map(|draft| draft["size_bytes"].clone()),
        Some(Value::Null)
    );
}

#[test]
fn an_image_for_a_disc_is_written_raw_only_anyway_behind_a_warning() {
    use bonk_ui::browse::BrowseMessage;
    let mut model = loaded();
    let mut catalog = nixos_catalog();
    if let CatalogState::Ready(systems) = &mut catalog {
        systems[0].choices[0].routes.drive = false;
        systems[0].choices[0].routes.vault = false;
    }
    model.catalog = catalog;
    for message in [
        BrowseMessage::Open,
        BrowseMessage::OpenSystem("NixOS".to_owned()),
        BrowseMessage::Whole(true),
    ] {
        let _ = model.update(Message::Browse(message));
    }
    let page = crate::browse::state(&model)["system"].clone();
    assert_eq!(page["anyway"], "Écrire quand même");
    let variant = &page["variants"][0];
    assert_eq!(variant["id"], Value::Null);
    assert_eq!(variant["download"], "nixos-aarch64");
    assert_eq!(variant["anyway"], "nixos-aarch64");
    let pressed = json!({"type": "catalog_write", "id": "nixos-aarch64", "anyway": true});
    if let Some(message) = message_of(&pressed, &model) {
        let _ = model.update(message);
    }
    let warning = state(&model)["panel"]["anyway"].clone();
    assert!(
        warning
            .as_str()
            .is_some_and(|text| text.contains("la clé risque de ne pas démarrer")),
        "{warning}"
    );
    assert_eq!(
        draft_of(&model).map(|draft| draft["raw"].clone()),
        Some(json!(true))
    );
}
