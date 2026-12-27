// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::analysis::ImageReport;
use bonk_hal::Bus;
use bonk_optical::{
    BLOCK, Burned, DiscState, Drive, Family, Fit, KINDS, OpticalError, Recording, Reload,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::BurnJob;
use crate::job::types::{SCHEMA_VERSION, SourceInfo};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DriveInfo {
    pub id: String,
    pub path: String,
    pub model: String,
    pub bus: Bus,
    pub families: Vec<&'static str>,
    pub records: Vec<&'static str>,
    pub disc: Option<InsertedDisc>,
    pub capacity_bytes: Option<u64>,
    pub mount_points: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct InsertedDisc {
    pub kind: Option<&'static str>,
    pub state: Option<&'static str>,
    pub volume: Option<String>,
    pub size_bytes: Option<u64>,
    pub catalog_image: Option<String>,
}

impl From<&Drive> for DriveInfo {
    fn from(drive: &Drive) -> Self {
        let families = Family::ALL
            .into_iter()
            .filter(|family| drive.records.iter().any(|kind| kind.family == *family))
            .map(Family::label)
            .collect();
        Self {
            id: drive.id.clone(),
            path: drive.path.clone(),
            model: drive.model.clone(),
            bus: drive.bus,
            families,
            records: drive.records.iter().map(|kind| kind.label).collect(),
            disc: drive.disc.as_ref().map(|disc| InsertedDisc {
                kind: disc.kind.map(|kind| kind.label),
                state: disc.state.map(DiscState::name),
                volume: disc.volume.clone(),
                size_bytes: disc.size_bytes,
                catalog_image: None,
            }),
            capacity_bytes: capacity(drive),
            mount_points: drive.mount_points.clone(),
        }
    }
}

pub(super) fn capacity(drive: &Drive) -> Option<u64> {
    let inserted = drive
        .disc
        .as_ref()
        .and_then(|disc| disc.kind)
        .filter(|kind| kind.recording != Recording::Pressed)
        .map(|kind| kind.family.largest_blocks());
    inserted
        .or_else(|| {
            drive
                .records
                .iter()
                .map(|kind| kind.family.largest_blocks())
                .max()
        })
        .map(|blocks| u64::from(blocks) * BLOCK as u64)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DiscReport {
    pub kind: String,
    pub write_once: bool,
    pub erase: bool,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
pub struct BurnedTrack {
    pub start_block: u32,
    pub blocks: u32,
}

impl From<Burned> for BurnedTrack {
    fn from(burned: Burned) -> Self {
        Self {
            start_block: burned.start,
            blocks: burned.blocks,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CopyCount {
    pub asked: u16,
    pub burned: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Tray {
    Reloaded,
    Ejected,
    Kept,
    Failed { error: String },
}

impl From<Result<Reload, OpticalError>> for Tray {
    fn from(reload: Result<Reload, OpticalError>) -> Self {
        match reload {
            Ok(Reload::Reloaded) => Self::Reloaded,
            Ok(Reload::Ejected) => Self::Ejected,
            Ok(Reload::Kept) => Self::Kept,
            Err(error) => {
                log::warn!("the disc was not reloaded: {error}");
                Self::Failed {
                    error: error.to_string(),
                }
            }
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BurnDone {
    pub schema_version: u32,
    pub event: &'static str,
    pub dry_run: bool,
    pub test: bool,
    pub speed: Option<u16>,
    pub copies: CopyCount,
    pub drive: DriveInfo,
    pub disc: DiscReport,
    pub source: SourceInfo,
    pub image: ImageReport,
    pub image_bytes: u64,
    pub sha256: String,
    pub sha256_checked: bool,
    pub unmounted: Vec<String>,
    pub sleep_blocked: bool,
    pub burned: Option<BurnedTrack>,
    pub verified: bool,
    pub tray: Option<Tray>,
}

pub(super) struct Measured {
    pub(super) source: SourceInfo,
    pub(super) image: ImageReport,
    pub(super) bytes: u64,
    pub(super) sha256: String,
}

impl BurnDone {
    pub(super) fn new(job: &BurnJob, drive: &Drive, fit: Fit, measured: Measured) -> Self {
        let known = KINDS.iter().find(|kind| kind.mmc == fit.profile);
        let kind = known.map_or_else(
            || format!("profile {:04x}h", fit.profile),
            |kind| kind.label.to_owned(),
        );
        Self {
            schema_version: SCHEMA_VERSION,
            event: if job.dry_run { "plan" } else { "result" },
            dry_run: job.dry_run,
            test: job.test,
            speed: job.speed,
            copies: CopyCount {
                asked: job.copies,
                burned: 0,
            },
            drive: DriveInfo::from(drive),
            disc: DiscReport {
                kind,
                write_once: known.is_some_and(|kind| kind.recording == Recording::Once),
                erase: fit.erases,
                free_bytes: u64::from(fit.free_blocks) * BLOCK as u64,
            },
            source: measured.source,
            image: measured.image,
            image_bytes: measured.bytes,
            sha256: measured.sha256,
            sha256_checked: job.expected_sha256.is_some(),
            unmounted: Vec::new(),
            sleep_blocked: false,
            burned: None,
            verified: false,
            tray: None,
        }
    }
}
