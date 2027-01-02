// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;
use std::sync::Mutex;

use bonk_catalog::manifest::{self, CatalogReport, Family, FamilyEntry, SavedReason, TRUSTED_KEYS};
use bonk_catalog::{Caches, icons};
use bonk_ui::catalog::CatalogState;
use serde_json::{Value, json};

use crate::{screen, vault};

static FAMILIES: Mutex<Vec<Family>> = Mutex::new(Vec::new());

pub(crate) type Fetch = dyn Fn(&str) -> Result<Vec<u8>, String>;

pub(crate) fn signed(address: &str, limit: u64, caches: Caches) -> Result<Vec<u8>, String> {
    bonk_catalog::fetch_through(address, limit, caches).map_err(|error| error.to_string())
}

pub(crate) fn network(address: &str) -> Result<Vec<u8>, String> {
    bonk_catalog::fetch_bytes(address).map_err(|error| error.to_string())
}

pub(crate) fn load(dir: &str, fetch: &manifest::Fetch<'_>) -> Result<(), String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let stops = crate::incognito::stops();
    let read = manifest::load(
        manifest::DEFAULT_BASE,
        Path::new(dir),
        now,
        &TRUSTED_KEYS,
        fetch,
    );
    let loaded = match read {
        Ok(loaded) => loaded,
        Err(_) if stops != crate::incognito::stops() => {
            let mut model = screen::lock(&screen::MODEL);
            let _ = model.update(bonk_ui::model::Message::CatalogStopped);
            return Ok(());
        }
        Err(error) => return Err(error.to_string()),
    };
    let mut catalog = loaded.catalog;
    vault::set_grub(
        manifest::DEFAULT_BASE,
        Path::new(dir),
        catalog.grub.take(),
        std::mem::take(&mut catalog.vault_families),
    );
    *screen::lock(&FAMILIES) = catalog.families.clone();
    let report = report(catalog, loaded.saved, dir);
    let shelf = bonk_ui::catalog::shelf(&report);
    let mut model = screen::lock(&screen::MODEL);
    let _ = model.update(bonk_ui::model::Message::CatalogLoaded(Ok(shelf)));
    Ok(())
}

fn report(catalog: manifest::Catalog, saved: Option<SavedReason>, dir: &str) -> CatalogReport {
    let mut images = catalog.images;
    images.sort_by(|a, b| {
        manifest::version_numbers(&b.version).cmp(&manifest::version_numbers(&a.version))
    });
    CatalogReport {
        schema_version: catalog.schema_version,
        sequence: catalog.sequence,
        expires_unix: catalog.expires_unix,
        saved_copy: saved.is_some(),
        saved_reason: saved,
        families: catalog
            .families
            .into_iter()
            .map(|family| FamilyEntry {
                icon_path: icons::cached(std::path::Path::new(dir), &family),
                id: family.id,
                name: family.name,
                category: family.category,
                uses: family.uses,
                not_affiliated_with: family.not_affiliated_with,
            })
            .collect(),
        images,
        taxonomy: catalog.taxonomy,
    }
}

pub(crate) fn missing_icons(dir: &str) -> Value {
    let dir = Path::new(dir);
    let wanted: Vec<Value> = screen::lock(&FAMILIES)
        .iter()
        .filter(|family| icons::cached(dir, family).is_none())
        .map(|family| json!(family.icon_sha256))
        .collect();
    Value::Array(wanted)
}

pub(crate) fn fetch_icon(dir: &str, sha256: &str, fetch: &Fetch) -> Result<(), String> {
    let family = screen::lock(&FAMILIES)
        .iter()
        .find(|family| family.icon_sha256.eq_ignore_ascii_case(sha256))
        .cloned()
        .ok_or("no family has this icon")?;
    let path = manifest::icon_path(manifest::DEFAULT_BASE, Path::new(dir), &family, fetch)
        .ok_or_else(|| format!("{}: logo not kept", family.id))?;
    show(&family.name, &path);
    Ok(())
}

fn show(name: &str, path: &Path) {
    let mut model = screen::lock(&screen::MODEL);
    if let CatalogState::Ready(systems) = &mut model.catalog {
        for system in systems.iter_mut().filter(|system| system.name == name) {
            system.icon = Some(path.to_path_buf());
        }
    }
}

#[cfg(test)]
mod tests {
    use bonk_ui::catalog::System;

    use super::*;

    const LOGO_SHA256: &str = "8f8cbb7dcf46e0bc7d53265749a6c17d116093a6ba95e442764060c76fd4a86c";

    #[test]
    fn without_a_verified_copy_the_error_gives_the_cause_not_the_network() {
        let dir = std::env::temp_dir().join(format!("bonk-android-cause-{}", std::process::id()));
        let refused = |address: &str, _: u64, _: Caches| Err(format!("HTTP 404: {address}"));
        let error = load(&dir.to_string_lossy(), &refused)
            .err()
            .unwrap_or_default();
        assert!(
            error.contains("HTTP 404: ") && error.ends_with("/catalog.json"),
            "{error}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn cut_by_a_change_of_route() -> std::io::Result<()> {
        use std::io::Read;

        let server = std::net::TcpListener::bind("127.0.0.1:0")?;
        let logo = format!("http://{}/debian.png", server.local_addr()?);
        let reading = std::thread::spawn(move || bonk_catalog::fetch_bytes(&logo).is_ok());
        let (mut stream, _) = server.accept()?;
        assert!(stream.read(&mut [0; 16])? > 0);
        let mut model = bonk_ui::model::Model {
            offline: true,
            ..bonk_ui::model::Model::default()
        };
        crate::incognito::follow_route(&mut model);
        assert_eq!(reading.join().ok(), Some(false));
        Ok(())
    }

    #[test]
    fn a_read_cut_by_a_change_of_route_is_not_a_failure() -> std::io::Result<()> {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args(["--ignored", "--exact", "catalog::tests::cut_in_its_process"])
            .output()?;
        let told = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && told.contains("1 passed"),
            "{told}"
        );
        Ok(())
    }

    #[test]
    #[ignore = "closes every connection of its process: run alone by the test above"]
    fn cut_in_its_process() {
        let dir = std::env::temp_dir().join(format!("bonk-android-cut-{}", std::process::id()));
        let before = crate::incognito::stops();
        let cut = |_: &str, _: u64, _: Caches| {
            if crate::incognito::stops() == before {
                cut_by_a_change_of_route().map_err(|error| error.to_string())?;
            }
            Err("the connection was closed".to_owned())
        };
        assert_eq!(load(&dir.to_string_lossy(), &cut), Ok(()));
        assert_eq!(crate::incognito::stops(), before + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_app_learns_why_the_copy_is_shown() -> Result<(), serde_json::Error> {
        for reason in [
            None,
            Some(SavedReason::NotReceived),
            Some(SavedReason::Refused),
        ] {
            let catalog = serde_json::from_value(json!({
                "schema_version": 2, "sequence": 1, "expires_unix": 2, "families": [], "images": [],
            }))?;
            let shelf = bonk_ui::catalog::shelf(&report(catalog, reason, "/nowhere"));
            let mut model = bonk_ui::model::Model::default();
            let _ = model.update(bonk_ui::model::Message::CatalogLoaded(Ok(shelf)));
            assert_eq!(model.catalog_saved, reason);
            assert_eq!(model.catalog_notice().is_some(), reason.is_some());
        }
        Ok(())
    }

    #[test]
    fn missing_logo_is_requested_then_kept_if_signed() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("bonk-android-icons-{}", std::process::id()));
        let logo = b"png";
        let family: Family = serde_json::from_value(json!({
            "id": "debian", "name": "Debian", "icon": "icons/debian.png", "icon_sha256": LOGO_SHA256,
        }))
        .map_err(|e| e.to_string())?;
        *screen::lock(&FAMILIES) = vec![family];
        screen::lock(&screen::MODEL).catalog = CatalogState::Ready(vec![System {
            id: String::new(),
            name: "Debian".to_owned(),
            uses: Vec::new(),
            base: None,
            icon: None,
            choices: Vec::new(),
            not_affiliated_with: None,
        }]);
        let dir_text = dir.to_string_lossy().into_owned();
        assert_eq!(missing_icons(&dir_text), json!([LOGO_SHA256]));
        let served = |answer: &'static [u8]| {
            move |address: &str| {
                assert_eq!(
                    address,
                    format!("{}icons/debian.png", manifest::DEFAULT_BASE)
                );
                Ok(answer.to_vec())
            }
        };
        assert!(fetch_icon(&dir_text, LOGO_SHA256, &served(b"other")).is_err());
        fetch_icon(&dir_text, LOGO_SHA256, &served(logo))?;
        assert_eq!(missing_icons(&dir_text), json!([]));
        let shown = match &screen::lock(&screen::MODEL).catalog {
            CatalogState::Ready(systems) => systems[0].icon.clone(),
            _ => None,
        };
        assert!(shown.is_some_and(|path| path.starts_with(&dir)));
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
