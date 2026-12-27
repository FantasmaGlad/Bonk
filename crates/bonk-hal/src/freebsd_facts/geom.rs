// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::collections::BTreeMap;

use super::xml::{self, Element};
use super::{RawGeom, RawProvider};
use crate::enumerate::EnumerateError;

pub const CONFXML: &str = "kern.geom.confxml";

fn malformed(detail: impl Into<String>) -> EnumerateError {
    EnumerateError::Malformed {
        what: CONFXML.to_owned(),
        detail: detail.into(),
    }
}

fn number<T: std::str::FromStr>(element: &Element, field: &str) -> Result<T, EnumerateError> {
    element
        .text_of(field)
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| malformed(format!("provider without a valid {field}")))
}

fn provider(element: &Element) -> Result<RawProvider, EnumerateError> {
    let config = element.first("config");
    let read = |field: &str| config.and_then(|config| config.text_of(field));
    Ok(RawProvider {
        name: element
            .text_of("name")
            .ok_or_else(|| malformed("provider without a name"))?,
        size_bytes: number(element, "mediasize")?,
        sector_size: number(element, "sectorsize")?,
        ident: read("ident"),
        descr: read("descr"),
        kind: read("type"),
        label: read("label"),
    })
}

fn consumed(geom: &Element, names: &BTreeMap<&str, &str>) -> Result<Vec<String>, EnumerateError> {
    geom.all("consumer")
        .map(|consumer| {
            consumer
                .first("provider")
                .and_then(|provider| provider.reference.as_deref())
                .and_then(|reference| names.get(reference))
                .map(|name| (*name).to_owned())
                .ok_or_else(|| malformed("consumer of an unknown provider"))
        })
        .collect()
}

pub fn geoms_from_confxml(text: &str) -> Result<Vec<RawGeom>, EnumerateError> {
    let mesh = xml::parse(text).map_err(malformed)?;
    if mesh.name != "mesh" {
        return Err(malformed(format!("root element {:?}", mesh.name)));
    }
    let names: BTreeMap<&str, &str> = mesh
        .all("class")
        .flat_map(|class| class.all("geom"))
        .flat_map(|geom| geom.all("provider"))
        .filter_map(|provider| Some((provider.id.as_deref()?, provider.first("name")?.text.trim())))
        .collect();
    let mut geoms = Vec::new();
    for class in mesh.all("class") {
        let class_name = class
            .text_of("name")
            .ok_or_else(|| malformed("class without a name"))?;
        if class_name == "DEV" {
            continue;
        }
        for geom in class.all("geom") {
            geoms.push(RawGeom {
                class: class_name.clone(),
                name: geom.text_of("name").unwrap_or_default(),
                consumes: consumed(geom, &names)?,
                providers: geom
                    .all("provider")
                    .map(provider)
                    .collect::<Result<_, _>>()?,
            });
        }
    }
    Ok(geoms)
}
