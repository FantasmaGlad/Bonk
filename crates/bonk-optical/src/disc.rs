// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::mmc::Status;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Cd,
    Dvd,
    DvdDualLayer,
    BluRay,
}

impl Family {
    pub const ALL: [Self; 4] = [Self::Cd, Self::Dvd, Self::DvdDualLayer, Self::BluRay];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Cd => "CD",
            Self::Dvd => "DVD",
            Self::DvdDualLayer => "DVD DL",
            Self::BluRay => "BD",
        }
    }

    #[must_use]
    pub fn kilobytes_per_second(self, multiple: u16) -> u32 {
        let single: u64 = match self {
            Self::Cd => 176_400,
            Self::Dvd | Self::DvdDualLayer => 1_385_000,
            Self::BluRay => 4_495_625,
        };
        u32::try_from((single * u64::from(multiple)).div_ceil(1000)).unwrap_or(u32::MAX)
    }

    #[must_use]
    pub fn largest_blocks(self) -> u32 {
        match self {
            Self::Cd => 360_000,
            Self::Dvd => 2_295_104,
            Self::DvdDualLayer => 4_173_824,
            Self::BluRay => 24_438_784,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recording {
    Pressed,
    Once,
    Rewritable,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Kind {
    pub profile: &'static str,
    pub mmc: u16,
    pub label: &'static str,
    pub family: Family,
    pub recording: Recording,
}

const TESTED: [u16; 3] = [0x09, 0x0A, 0x11];

impl Kind {
    #[must_use]
    pub fn tested(&self) -> bool {
        TESTED.contains(&self.mmc)
    }
}

const fn kind(
    profile: &'static str,
    mmc: u16,
    label: &'static str,
    family: Family,
    recording: Recording,
) -> Kind {
    Kind {
        profile,
        mmc,
        label,
        family,
        recording,
    }
}

pub static KINDS: [Kind; 20] = [
    kind("CD", 0x08, "CD-ROM", Family::Cd, Recording::Pressed),
    kind("CD_R", 0x09, "CD-R", Family::Cd, Recording::Once),
    kind("CD_RW", 0x0A, "CD-RW", Family::Cd, Recording::Rewritable),
    kind("DVD", 0x10, "DVD-ROM", Family::Dvd, Recording::Pressed),
    kind("DVD_R", 0x11, "DVD-R", Family::Dvd, Recording::Once),
    kind("DVD_R_DDR", 0x18, "DVD-R", Family::Dvd, Recording::Once),
    kind(
        "DVD_RAM",
        0x12,
        "DVD-RAM",
        Family::Dvd,
        Recording::Rewritable,
    ),
    kind(
        "DVD_RW_RO",
        0x13,
        "DVD-RW",
        Family::Dvd,
        Recording::Rewritable,
    ),
    kind(
        "DVD_RW_SEQ",
        0x14,
        "DVD-RW",
        Family::Dvd,
        Recording::Rewritable,
    ),
    kind(
        "DVD_R_DL_SEQ",
        0x15,
        "DVD-R DL",
        Family::DvdDualLayer,
        Recording::Once,
    ),
    kind(
        "DVD_R_DL_JR",
        0x16,
        "DVD-R DL",
        Family::DvdDualLayer,
        Recording::Once,
    ),
    kind(
        "DVD_RW_DL",
        0x17,
        "DVD-RW DL",
        Family::DvdDualLayer,
        Recording::Rewritable,
    ),
    kind("DVD_PLUS_R", 0x1B, "DVD+R", Family::Dvd, Recording::Once),
    kind(
        "DVD_PLUS_RW",
        0x1A,
        "DVD+RW",
        Family::Dvd,
        Recording::Rewritable,
    ),
    kind(
        "DVD_PLUS_R_DL",
        0x2B,
        "DVD+R DL",
        Family::DvdDualLayer,
        Recording::Once,
    ),
    kind(
        "DVD_PLUS_RW_DL",
        0x2A,
        "DVD+RW DL",
        Family::DvdDualLayer,
        Recording::Rewritable,
    ),
    kind("BD", 0x40, "BD-ROM", Family::BluRay, Recording::Pressed),
    kind("BD_R_SRM", 0x41, "BD-R", Family::BluRay, Recording::Once),
    kind("BD_R_RRM", 0x42, "BD-R", Family::BluRay, Recording::Once),
    kind(
        "BD_RE",
        0x43,
        "BD-RE",
        Family::BluRay,
        Recording::Rewritable,
    ),
];

#[must_use]
pub fn test_discs() -> Vec<&'static str> {
    let mut labels: Vec<&'static str> = KINDS
        .iter()
        .filter(|kind| kind.tested())
        .map(|kind| kind.label)
        .collect();
    labels.dedup();
    labels
}

pub(crate) fn recordable(records: impl Fn(&Kind) -> bool) -> Vec<&'static Kind> {
    let mut kinds: Vec<&'static Kind> = KINDS
        .iter()
        .filter(|kind| kind.recording != Recording::Pressed && records(kind))
        .collect();
    kinds.dedup_by_key(|kind| kind.label);
    kinds
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscState {
    Blank,
    Appendable,
    Complete,
    Other,
}

impl DiscState {
    #[must_use]
    pub fn from_udev(value: &str) -> Option<Self> {
        [Self::Blank, Self::Appendable, Self::Complete, Self::Other]
            .into_iter()
            .find(|state| state.name() == value)
    }

    pub(crate) const fn of(status: Status) -> Self {
        match status {
            Status::Empty => Self::Blank,
            Status::Incomplete => Self::Appendable,
            Status::Complete => Self::Complete,
            Status::Other => Self::Other,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Blank => "blank",
            Self::Appendable => "appendable",
            Self::Complete => "complete",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disc {
    pub kind: Option<&'static Kind>,
    pub state: Option<DiscState>,
    pub volume: Option<String>,
    pub size_bytes: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_profile_once_and_each_label_in_one_run() {
        for (i, kind) in KINDS.iter().enumerate() {
            assert!(
                KINDS[..i]
                    .iter()
                    .all(|k| k.profile != kind.profile && k.mmc != kind.mmc),
                "{}",
                kind.profile
            );
            let first = KINDS.iter().position(|k| k.label == kind.label);
            assert!(
                first == Some(i) || KINDS[i - 1].label == kind.label,
                "{}",
                kind.label
            );
        }
    }
}
