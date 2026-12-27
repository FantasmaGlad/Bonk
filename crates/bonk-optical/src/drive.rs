// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Bus;

use crate::disc::{Disc, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    pub id: String,
    pub path: String,
    pub model: String,
    pub bus: Bus,
    pub records: Vec<&'static Kind>,
    pub disc: Option<Disc>,
    pub mount_points: Vec<String>,
}
