#![allow(clippy::expect_used)]

use bonk_ui::browse::{BrowseMessage, DownloadState};
use bonk_ui::catalog::{Choice, System};
use bonk_ui::settings::Screen;

use super::*;

const SHA256: &str = "ab";

fn on_debian_page() -> Model {
    let choice = Choice {
        id: "debian-live".to_owned(),
        name: "Debian".to_owned(),
        edition: None,
        label: "13".to_owned(),
        end_of_life: false,
        note: None,
        source: ChoiceSource::Download {
            url: "https://d/debian-live.iso".to_owned(),
            sha256: SHA256.to_owned(),
            file_name: None,
            hybrid: false,
        },
        desktop: None,
        media: "usb".to_owned(),
        arch: "x86_64".to_owned(),
        boot: None,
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
fn url_and_hash_come_from_the_signed_catalog() {
    let mut model = on_debian_page();
    assert_eq!(
        start(&mut model),
        [json!({
            "do": "download_image",
            "url": "https://d/debian-live.iso",
            "sha256": SHA256,
            "name": "debian-live.iso",
            "proxy": null,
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
            file_name: Some("GLF-OS-STABLE.iso".to_owned()),
            hybrid: false,
        };
    }
    assert_eq!(start(&mut model)[0]["name"], "GLF-OS-STABLE.iso");
}

#[test]
fn progress_and_failure_go_to_the_running_download() {
    let mut model = on_debian_page();
    let _ = start(&mut model);
    let progress = json!({"type": "download", "done": 5, "total": 10, "rate": 1.0});
    assert!(matches!(
        message_of(&progress, &model),
        Some(Message::Browse(BrowseMessage::DownloadEvent(
            Event::Progress { done: 5, .. }
        )))
    ));
    let start_write = json!({"type": "start"});
    assert!(
        message_of(&start_write, &model).is_none(),
        "the drive waits"
    );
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
fn image_withdrawn_by_its_publisher_is_explained_as_on_the_command_line() {
    let mut model = on_debian_page();
    let _ = start(&mut model);
    let cases = [(404, true), (410, true), (503, false)];
    for (status, replaced) in cases {
        let failed = json!({
            "type": "failed", "message": format!("HTTP {status}"), "code": "E3008",
            "url": "https://d/debian-live.iso", "status": status,
        });
        let message = match message_of(&failed, &model) {
            Some(Message::Browse(BrowseMessage::DownloadEvent(Event::Finished(
                Outcome::Failed { message, .. },
            )))) => message,
            _ => String::new(),
        };
        assert!(
            message.starts_with("https://d/debian-live.iso: the server answers"),
            "{message}"
        );
        assert_eq!(message.contains("next publication"), replaced, "{message}");
    }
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
    };
    let input = json!({"type": "catalog_download", "action": "start", "id": "debian-live"});
    assert!(message_of(&input, &model).is_none());
}
