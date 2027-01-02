// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used)]

use bonk_ui::browse::DownloadState;
use bonk_ui::catalog::{Choice, System};
use bonk_ui::settings::Screen;

use super::*;

const SHA256: &str = "ab";

fn on_debian_page() -> Model {
    let choice = Choice {
        id: "debian-live".to_owned(),
        name: "Debian".to_owned(),
        version: "13".to_owned(),
        channel: bonk_catalog::manifest::Channel::Stable,
        edition: None,
        label: "13".to_owned(),
        end_of_life: false,
        note: None,
        source: ChoiceSource::Download {
            url: "https://d/debian-live.iso".to_owned(),
            sha256: SHA256.to_owned(),
            size_bytes: 3_000_000_000,
            file_name: None,
            hybrid: false,
        },
        desktop: None,
        media: "usb".to_owned(),
        arch: "x86_64".to_owned(),
        boot: None,
        routes: bonk_catalog::search::Routes {
            drive: true,
            vault: true,
            disc: true,
            size_bytes: None,
        },
    };
    let mut model = loaded();
    model.lang = Lang::Fr;
    model.catalog = CatalogState::Ready(vec![System {
        id: String::new(),
        name: "Debian".to_owned(),
        uses: Vec::new(),
        base: None,
        icon: None,
        choices: vec![choice],
        not_affiliated_with: None,
    }]);
    model.screen = Screen::Catalog;
    model.browse.opened = Some("Debian".to_owned());
    model
}

fn start(model: &mut Model) -> Vec<Value> {
    let input = json!({"type": "catalog_download", "action": "start", "id": "debian-live"});
    let message = message_of(&input, model).expect("parsed");
    let effects = model.update(message);
    effects_out(model, effects, None)
}

#[test]
fn url_hash_and_size_come_from_the_signed_catalog() {
    let mut model = on_debian_page();
    assert_eq!(
        start(&mut model),
        [json!({
            "do": "download_image",
            "url": "https://d/debian-live.iso",
            "sha256": SHA256,
            "size_bytes": 3_000_000_000_u64,
            "name": "debian-live.iso",
        })]
    );
    assert!(start(&mut model).is_empty(), "one at a time");
}

#[test]
fn share_url_takes_the_name_given_by_the_catalog() {
    let mut model = on_debian_page();
    if let CatalogState::Ready(systems) = &mut model.catalog {
        systems[0].choices[0].source = ChoiceSource::Download {
            url: "https://share.example/files/686/download".to_owned(),
            sha256: SHA256.to_owned(),
            size_bytes: 3_000_000_000,
            file_name: Some("GLF-OS-STABLE.iso".to_owned()),
            hybrid: false,
        };
    }
    assert_eq!(start(&mut model)[0]["name"], "GLF-OS-STABLE.iso");
}

#[test]
fn a_failure_goes_to_the_running_download() {
    let mut model = on_debian_page();
    let _ = start(&mut model);
    let failed = json!({"type": "failed", "message": "cut", "code": "E3009"});
    let message = message_of(&failed, &model).expect("parsed");
    let _ = model.update(message);
    assert!(matches!(
        model.browse.download,
        Some(DownloadState::Finished {
            outcome: Outcome::Failed { .. },
            ..
        })
    ));
}

#[test]
fn saved_image_says_where_it_is() {
    let mut model = on_debian_page();
    let _ = start(&mut model);
    let saved = json!({"type": "downloaded", "path": "Download/debian-live.iso", "bytes": 3_000_000_000_u64});
    let message = message_of(&saved, &model).expect("parsed");
    let _ = model.update(message);
    let page = crate::browse::state(&model);
    assert_eq!(
        page["system"]["downloading"]["line"],
        "Image téléchargée et contrôlée, enregistrée dans Download/debian-live.iso (3,0 Go)."
    );
    assert_eq!(page["system"]["downloading"]["action"], "dismiss");
    assert_eq!(page["system"]["busy"], false);
}

#[test]
fn download_waits_for_a_write_to_finish() {
    let mut model = on_debian_page();
    model.write = WriteState::Running {
        disk_id: "usb-S1".to_owned(),
        pid: Some(0),
        phase: Phase::Write,
        done: 0,
        total: None,
        rate: 0.0,
        copy: None,
    };
    assert!(start(&mut model).is_empty());
    assert!(!model.downloading());
    let page = crate::browse::state(&model)["system"].clone();
    assert_eq!(page["busy"], true);
    assert_eq!(
        page["refusal"],
        "Une écriture est en cours : le téléchargement attend sa fin."
    );
}

#[test]
fn a_stopped_download_holds_its_button() {
    let mut model = on_debian_page();
    let _ = start(&mut model);
    let button = |model: &Model| {
        let panel = crate::browse::state(model)["system"]["downloading"].clone();
        (panel["button"].clone(), panel["enabled"].clone())
    };
    assert_eq!(button(&model), (json!("Annuler"), json!(true)));
    let _ = model.update(Message::Browse(
        bonk_ui::browse::BrowseMessage::CancelDownload,
    ));
    assert_eq!(button(&model), (json!("Arrêt en cours..."), json!(false)));
}
