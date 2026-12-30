// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
struct Table {
    families: Vec<CaseFamily>,
    images: Vec<CaseImage>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct CaseFamily {
    id: String,
    name: String,
    uses: Vec<String>,
    category: Option<String>,
}

#[derive(Deserialize)]
struct CaseImage {
    id: String,
    family: String,
    name: String,
    version: String,
    channel: Channel,
    edition: Option<String>,
    desktop: Option<String>,
    media: Option<String>,
    usb_boot: bool,
    arch: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CaseQuery {
    text: String,
    uses: Option<String>,
    base: Option<String>,
    desktop: Option<String>,
    media: Option<String>,
    arch: Option<String>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    query: CaseQuery,
    images: Vec<String>,
}

fn kept(table: &Table, query: &Query) -> Vec<String> {
    table
        .images
        .iter()
        .filter(|image| {
            let family = table.families.iter().find(|f| f.id == image.family);
            family.is_some_and(|family| {
                let family = FamilyFacts {
                    id: &family.id,
                    name: &family.name,
                    uses: &family.uses,
                    base: family.category.as_deref(),
                };
                let facts = ImageFacts {
                    name: &image.name,
                    version: &image.version,
                    channel: image.channel,
                    edition: image.edition.as_deref(),
                    desktop: image.desktop.as_deref(),
                    media: media_of(image.media.as_deref(), image.usb_boot),
                    arch: &image.arch,
                    routes: Routes::default(),
                };
                query.keeps_family(family) && query.keeps_image(family, facts)
            })
        })
        .map(|image| image.id.clone())
        .collect()
}

#[test]
fn case_table_shared_with_the_website() -> Result<(), serde_json::Error> {
    let table: Table = serde_json::from_str(include_str!("cases.json"))?;
    for case in &table.cases {
        let query = Query {
            text: case.query.text.clone(),
            uses: case.query.uses.clone(),
            base: case.query.base.clone(),
            desktop: case.query.desktop.clone(),
            media: case.query.media.clone(),
            arch: case.query.arch.clone(),
            support: None,
        };
        assert_eq!(kept(&table, &query), case.images, "{}", case.name);
    }
    Ok(())
}

#[test]
fn a_support_filters_like_the_other_kinds() {
    let facts = |routes| ImageFacts {
        name: "N",
        version: "1",
        channel: Channel::Stable,
        edition: None,
        desktop: None,
        media: "usb",
        arch: "x86_64",
        routes,
    };
    let raw = Routes {
        drive: true,
        vault: true,
        disc: false,
        size_bytes: Some(9),
    };
    let disc_only = Routes {
        drive: false,
        vault: false,
        disc: true,
        size_bytes: Some(9),
    };
    let on = |support| Query {
        support: Some(support),
        ..Query::default()
    };
    let disc = Support::Disc {
        free_bytes: Some(9),
    };
    assert!(Query::default().keeps_kind(facts(disc_only)));
    assert!(on(Support::Drive).keeps_kind(facts(raw)));
    assert!(!on(Support::Drive).keeps_kind(facts(disc_only)));
    assert!(on(disc).keeps_kind(facts(disc_only)));
    assert!(!on(disc).keeps_kind(facts(raw)));
    let wrong_arch = Query {
        arch: Some("aarch64".to_owned()),
        ..on(disc)
    };
    assert!(!wrong_arch.keeps_kind(facts(disc_only)));
}

#[test]
fn decomposable_accents_drop_others_stay() {
    assert_eq!(fold("Élan ÇA Ŝ"), "elan ca s");
    assert_eq!(fold("e\u{301}"), "e");
    assert_eq!(fold("Øß"), "øß");
}
