// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::PathBuf;
use std::time::Instant;

use crate::catalog::{CatalogState, find_sha256};
use crate::model::{Effect, Effects, Focus, Model, WriteState};
use crate::settings::Screen;
use crate::source::ImageSource;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub name: String,
    pub sha256: String,
    pub bytes: u64,
    pub partial: bool,
    pub modified: Option<u64>,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Listing {
    #[default]
    Loading,
    Ready(Vec<Kept>),
    Failed(String),
}

#[derive(Debug, Default)]
pub struct LibraryState {
    pub listing: Listing,
    pub removing: Option<String>,
    pub removed: Option<Instant>,
    pub error: Option<String>,
    pub chosen: Option<ImageSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryMessage {
    Open,
    Close,
    Listed(Result<Vec<Kept>, String>),
    Remove(String),
    Removed(Result<(), String>),
    Write(String),
}

pub fn parse(json: &[u8]) -> Result<Vec<Kept>, String> {
    let report: serde_json::Value =
        serde_json::from_slice(json).map_err(|error| error.to_string())?;
    let directory = report["directory"]
        .as_str()
        .map(PathBuf::from)
        .ok_or("no cache directory in the answer")?;
    let entries = report["entries"]
        .as_array()
        .ok_or("no image list in the answer")?;
    let mut kept: Vec<Kept> = entries
        .iter()
        .filter_map(|entry| {
            let name = entry["name"].as_str()?.to_owned();
            let sha256 = entry["sha256"].as_str()?.to_owned();
            Some(Kept {
                path: directory.join("images").join(&sha256).join(&name),
                bytes: entry["bytes"].as_u64()?,
                partial: entry["partial"].as_bool()?,
                modified: entry["modified"].as_u64(),
                name,
                sha256,
            })
        })
        .collect();
    kept.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(kept)
}

impl Model {
    #[must_use]
    pub fn kept(&self) -> &[Kept] {
        match &self.library.listing {
            Listing::Ready(kept) => kept,
            Listing::Loading | Listing::Failed(_) => &[],
        }
    }

    #[must_use]
    pub fn kept_label(&self, sha256: &str) -> Option<&str> {
        match &self.catalog {
            CatalogState::Ready(systems) => {
                find_sha256(systems, sha256).map(|choice| choice.label.as_str())
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn can_remove_kept(&self) -> bool {
        self.library.removing.is_none()
            && !self.just_removed()
            && !matches!(self.write, WriteState::Running { .. })
    }

    pub fn apply_library(&mut self, message: LibraryMessage) -> Effects {
        match message {
            LibraryMessage::Open => self.open_library(),
            LibraryMessage::Close => {
                self.screen = Screen::Main;
                self.focus = Some(Focus::Library);
                Vec::new()
            }
            LibraryMessage::Listed(result) => {
                self.library.listing = match result {
                    Ok(kept) => Listing::Ready(kept),
                    Err(error) => Listing::Failed(error),
                };
                self.fix_focus();
                Vec::new()
            }
            LibraryMessage::Remove(sha256) => {
                if !self.can_remove_kept() {
                    return Vec::new();
                }
                self.library.error = None;
                self.library.removing = Some(sha256.clone());
                vec![Effect::RemoveKept(sha256)]
            }
            LibraryMessage::Removed(result) => {
                self.library.removing = None;
                self.library.removed = result.is_ok().then(Instant::now);
                self.library.error = result.err();
                vec![Effect::ListKept]
            }
            LibraryMessage::Write(sha256) => self.write_kept(&sha256),
        }
    }

    fn open_library(&mut self) -> Effects {
        self.screen = Screen::Library;
        self.focus = Some(Focus::CloseLibrary);
        self.library.listing = Listing::Loading;
        self.library.error = None;
        let mut effects = vec![Effect::ListKept];
        if !self.offline
            && matches!(
                self.catalog,
                CatalogState::NotLoaded | CatalogState::Failed(_)
            )
        {
            effects.extend(self.read_catalog());
        }
        effects
    }

    fn write_kept(&mut self, sha256: &str) -> Effects {
        let Some(kept) = self
            .kept()
            .iter()
            .find(|kept| kept.sha256 == sha256 && !kept.partial)
        else {
            return Vec::new();
        };
        let source = ImageSource::Kept {
            path: kept.path.clone(),
            sha256: kept.sha256.clone(),
        };
        self.screen = Screen::Main;
        self.requested = None;
        if matches!(self.write, WriteState::Draft { .. }) {
            self.fill_draft(&source);
            self.focus = Some(Focus::Action);
        } else {
            self.library.chosen = Some(source);
            self.focus = None;
        }
        Vec::new()
    }

    #[must_use]
    pub fn library_focus_order(&self) -> Vec<Focus> {
        let mut order = vec![Focus::CloseLibrary];
        for kept in self.kept() {
            if !kept.partial {
                order.push(Focus::KeptWrite(kept.sha256.clone()));
            }
            order.push(Focus::KeptRemove(kept.sha256.clone()));
        }
        order
    }
}

#[must_use]
pub fn day(seconds: u64) -> String {
    let (year, month, day) = bonk_core::date::civil_from_days(seconds / 86_400);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;
    use crate::model::Message;

    const LISTING: &str = r#"{"schema_version":1,"directory":"/cache","total_bytes":12,"removed_bytes":null,
        "entries":[
            {"name":"older.iso","sha256":"aa","bytes":5,"partial":false,"modified":100},
            {"name":"newer.iso","sha256":"bb","bytes":4,"partial":false,"modified":200},
            {"name":"cut.iso.part","sha256":"cc","bytes":3,"partial":true}
        ]}"#;

    fn opened() -> Model {
        let mut model = Model::default();
        model.apply(Message::Library(LibraryMessage::Open));
        model.apply(Message::Library(LibraryMessage::Listed(parse(
            LISTING.as_bytes(),
        ))));
        model
    }

    #[test]
    fn list_reads_newest_first() {
        let kept = parse(LISTING.as_bytes()).expect("listing parsed");
        let names: Vec<_> = kept.iter().map(|k| k.name.as_str()).collect();
        assert_eq!(names, ["newer.iso", "older.iso", "cut.iso.part"]);
        assert_eq!(kept[0].path, PathBuf::from("/cache/images/bb/newer.iso"));
        assert_eq!(kept[2].modified, None);
        assert!(parse(b"{}").is_err());
    }

    #[test]
    fn open_reads_the_cache_and_the_catalog() {
        let mut model = Model::default();
        let effects = model.apply(Message::Library(LibraryMessage::Open));
        assert_eq!(model.screen, Screen::Library);
        assert!(matches!(
            effects[..],
            [Effect::ListKept, Effect::LoadCatalog { proxy: None }]
        ));
        model.navigate(crate::model::Nav::Escape);
        assert_eq!(model.screen, Screen::Main);
        assert_eq!(model.focus, Some(Focus::Library));
    }

    #[test]
    fn cut_download_is_not_written() {
        let mut model = opened();
        assert!(
            !model
                .library_focus_order()
                .contains(&Focus::KeptWrite("cc".into()))
        );
        model.apply(Message::Library(LibraryMessage::Write("cc".into())));
        assert_eq!(model.screen, Screen::Library);
        assert_eq!(model.library.chosen, None);
    }

    #[test]
    fn writing_without_a_key_fills_the_next_panel() {
        let mut model = opened();
        model.apply(Message::Library(LibraryMessage::Write("bb".into())));
        assert_eq!(model.screen, Screen::Main);
        assert_eq!(
            model.library.chosen,
            Some(ImageSource::Kept {
                path: PathBuf::from("/cache/images/bb/newer.iso"),
                sha256: "bb".into()
            })
        );
    }

    #[test]
    fn disk_is_asked_for_again_only_after_the_write_in_progress() {
        let line = Some("newer.iso est choisie : sélectionnez le disque où l'écrire.".to_owned());
        let running = WriteState::Running {
            disk_id: "usb-key".into(),
            pid: None,
            phase: bonk_core::write::Phase::Write,
            done: 1,
            total: Some(2),
            rate: 1.0,
            copy: None,
        };
        let finished = WriteState::Finished {
            disk_id: "usb-key".into(),
            outcome: crate::event::Outcome::Failed {
                code: None,
                message: String::new(),
            },
        };
        for held in [running, finished] {
            let mut model = opened();
            model.write = held;
            model.apply(Message::Library(LibraryMessage::Write("bb".into())));
            assert_eq!(model.chosen_image_line(), None);
            model.apply(Message::DismissWrite);
            assert_eq!(model.chosen_image_line(), line);
        }
    }

    #[test]
    fn one_removal_at_a_time_then_reread() {
        let mut model = opened();
        let effects = model.apply(Message::Library(LibraryMessage::Remove("aa".into())));
        assert_eq!(effects, [Effect::RemoveKept("aa".into())]);
        assert!(
            model
                .apply(Message::Library(LibraryMessage::Remove("bb".into())))
                .is_empty()
        );
        let effects = model.apply(Message::Library(LibraryMessage::Removed(Err(
            "refused".into()
        ))));
        assert_eq!(effects, [Effect::ListKept]);
        assert_eq!(model.library.error.as_deref(), Some("refused"));
        assert!(model.can_remove_kept());
    }

    #[test]
    fn dates() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(951_782_400), "2000-02-29");
        assert_eq!(day(1_794_441_600), "2026-11-12");
        assert_eq!(day(1_794_527_999), "2026-11-12");
    }
}
