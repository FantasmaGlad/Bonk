// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod geom;
mod normalize;
#[cfg(test)]
mod tests;
mod xml;

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::disk::Disk;
use crate::enumerate::{EnumerateError, SourceRead};
use crate::redact;

pub use geom::{CONFXML, geoms_from_confxml};
pub use normalize::normalize;

pub const SOURCE: &str = "freebsd:facts";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawProvider {
    pub name: String,
    pub size_bytes: u64,
    pub sector_size: u32,
    #[serde(default)]
    pub ident: Option<String>,
    #[serde(default)]
    pub descr: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawGeom {
    pub class: String,
    pub name: String,
    #[serde(default)]
    pub consumes: Vec<String>,
    #[serde(default)]
    pub providers: Vec<RawProvider>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawMount {
    pub from: String,
    pub on: String,
    pub fs: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Attachment {
    pub device: String,
    pub controller: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawFacts {
    pub geoms: Vec<RawGeom>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub mounts: Vec<RawMount>,
}

fn is_unit(name: &str) -> bool {
    let driver = name.trim_end_matches(|c: char| c.is_ascii_digit());
    driver.len() < name.len()
        && !driver.is_empty()
        && driver.bytes().all(|b| b.is_ascii_lowercase())
}

#[must_use]
pub fn attachments_from_msgbuf(text: &str) -> Vec<Attachment> {
    let mut found: Vec<Attachment> = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let (Some(device), Some("at"), Some(controller), Some("bus")) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            continue;
        };
        if is_unit(device) {
            found.retain(|known| known.device != device);
            found.push(Attachment {
                device: device.to_owned(),
                controller: controller.to_owned(),
            });
        }
    }
    found
}

pub(crate) fn from_capture(reads: &[SourceRead]) -> Option<Result<Vec<Disk>, EnumerateError>> {
    crate::enumerate::captured::<RawFacts>(reads, SOURCE)
        .map(|facts| facts.and_then(|facts| normalize(&facts)))
}

fn masked_aliases(facts: &RawFacts) -> BTreeMap<String, String> {
    facts
        .geoms
        .iter()
        .filter(|geom| geom.class == "LABEL")
        .flat_map(|geom| &geom.providers)
        .enumerate()
        .map(|(index, provider)| {
            let prefix = provider
                .name
                .split_once('/')
                .map_or("", |(prefix, _)| prefix);
            (
                provider.name.clone(),
                format!("{prefix}/{}{index}", redact::HIDDEN),
            )
        })
        .collect()
}

#[must_use]
pub fn sanitize(content: &str) -> String {
    let Ok(mut facts) = serde_json::from_str::<RawFacts>(content) else {
        return String::new();
    };
    let aliases = masked_aliases(&facts);
    let rename = |name: &mut String| {
        if let Some(masked) = aliases.get(name.as_str()) {
            name.clone_from(masked);
        }
    };
    for geom in &mut facts.geoms {
        geom.consumes.iter_mut().for_each(rename);
        for provider in &mut geom.providers {
            rename(&mut provider.name);
            provider.ident = provider.ident.as_ref().map(|_| redact::SERIAL.to_owned());
            provider.label = provider.label.as_ref().map(|_| redact::HIDDEN.to_owned());
        }
        if geom.class == "VFS" {
            geom.name = redact::HIDDEN.to_owned();
        }
    }
    for mount in &mut facts.mounts {
        if let Some(device) = mount.from.strip_prefix("/dev/") {
            let mut device = device.to_owned();
            rename(&mut device);
            mount.from = format!("/dev/{device}");
        }
        if mount.on.starts_with("/media/") {
            mount.on = format!("/media/{}", redact::HIDDEN);
        }
    }
    serde_json::to_string(&facts).unwrap_or_default()
}
