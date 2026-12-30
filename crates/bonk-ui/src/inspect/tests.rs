// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used)]

use std::time::Instant;

use bonk_hal::Lang;
use serde_json::json;

use crate::command::ViewOptions;
use crate::model::{Effect, Message, Model, WriteState};

const LOCAL: &str = "/home/alice/images/dvd.iso";

fn drafting(image: &str, raw: bool, lang: Lang) -> Model {
    let mut model = Model::new(ViewOptions::default(), lang).0;
    model.write = WriteState::Draft {
        disk_id: "usb-a".to_owned(),
        image: image.to_owned(),
        hash: String::new(),
        raw,
        mbr: false,
        chosen: Instant::now(),
    };
    model
}

fn report(refusal: Option<&str>) -> serde_json::Value {
    json!({
        "route": if refusal.is_some() { json!(null) } else { json!("raw") },
        "refusal": refusal,
        "efi_loaders": [{"machine": "x86_64", "signer": "unsigned"}],
    })
}

#[test]
fn local_image_is_inspected_once_then_gives_secure_boot() {
    let mut model = drafting(LOCAL, false, Lang::En);
    assert_eq!(
        model.update(Message::Clock),
        [Effect::InspectImage(LOCAL.to_owned())]
    );
    assert_eq!(model.update(Message::Clock), []);
    assert_eq!(model.boot_line(), None);
    let _ = model.update(Message::Inspected(LOCAL.to_owned(), Some(report(None))));
    let line = model.boot_line().expect("Secure Boot");
    assert!(line.starts_with("Secure Boot: unsigned loader"), "{line}");
}

#[test]
fn url_or_empty_field_is_not_inspected() {
    for image in ["https://example.org/debian.iso", "  "] {
        let mut model = drafting(image, false, Lang::Fr);
        assert_eq!(model.update(Message::Clock), [], "{image}");
    }
}

#[test]
fn refusal_is_reported_before_the_write_except_in_raw_mode() {
    let refusal = "ISO without disk boot: it would not boot from a USB drive";
    for (raw, expected) in [
        (false, format!("Bonk refuse cette image : {refusal}")),
        (true, "Secure Boot : chargeur non signé".to_owned()),
    ] {
        let mut model = drafting(LOCAL, raw, Lang::Fr);
        let _ = model.update(Message::Clock);
        let _ = model.update(Message::Inspected(
            LOCAL.to_owned(),
            Some(report(Some(refusal))),
        ));
        let line = model.boot_line().expect("line");
        assert!(line.starts_with(&expected), "{line}");
    }
}

#[test]
fn answer_for_another_image_or_a_failure_says_nothing() {
    let mut model = drafting(LOCAL, false, Lang::En);
    let _ = model.update(Message::Clock);
    let _ = model.update(Message::Inspected(
        "/other.iso".to_owned(),
        Some(report(None)),
    ));
    assert_eq!(model.boot_line(), None);
    let _ = model.update(Message::Inspected(LOCAL.to_owned(), None));
    assert_eq!(model.boot_line(), None);
    if let WriteState::Draft { image, .. } = &mut model.write {
        "/home/alice/images/other.iso".clone_into(image);
    }
    assert_eq!(model.boot_line(), None);
    assert_eq!(
        model.update(Message::Clock),
        [Effect::InspectImage(
            "/home/alice/images/other.iso".to_owned()
        )]
    );
}

#[test]
fn catalog_image_gives_its_proof_and_secure_boot_without_download() {
    use bonk_catalog::manifest::{Boot, Proved};

    use crate::catalog::{CatalogState, Choice, ChoiceSource, System};

    let url = "https://cdimage.debian.org/debian-13.iso";
    let choice = Choice {
        id: "debian-13-netinst-x86_64".to_owned(),
        name: "Debian".to_owned(),
        version: "13".to_owned(),
        channel: bonk_catalog::manifest::Channel::Stable,
        edition: None,
        label: "13".to_owned(),
        end_of_life: false,
        note: None,
        source: ChoiceSource::Download {
            url: url.to_owned(),
            sha256: "ab".repeat(32),
            size_bytes: 3_000_000_000,
            file_name: None,
            hybrid: false,
        },
        desktop: None,
        media: "usb".to_owned(),
        arch: "x86_64".to_owned(),
        boot: Some(Boot {
            firmware: vec!["bios".to_owned(), "secureboot".to_owned()],
            proved: Some(Proved {
                date: "2026-11-23".to_owned(),
                bench: "https://github.com/o/r/actions/runs/1".to_owned(),
            }),
            secure_boot: Some(json!({"microsoft_uefi_ca": ["Microsoft UEFI CA 2023"]})),
        }),
        routes: bonk_catalog::search::Routes {
            drive: true,
            vault: true,
            disc: true,
            size_bytes: None,
        },
    };
    assert_eq!(
        crate::browse::variant_facts(&choice, Lang::Fr),
        "Clé USB · démarrage prouvé le 2026-11-23 : BIOS, Secure Boot"
    );
    let mut model = drafting(url, false, Lang::En);
    model.catalog = CatalogState::Ready(vec![System {
        id: "debian".to_owned(),
        name: "Debian".to_owned(),
        uses: Vec::new(),
        base: None,
        icon: None,
        choices: vec![choice],
        not_affiliated_with: None,
    }]);
    assert_eq!(model.update(Message::Clock), []);
    let line = model.boot_line().expect("Secure Boot du catalogue");
    assert!(
        line.contains("Microsoft UEFI CA 2023, Microsoft's third-party authority"),
        "{line}"
    );
}
