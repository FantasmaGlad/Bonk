// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::{Bus, Disk, DiskKind, Partition};

use crate::disc::{Disc, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    pub id: String,
    pub path: String,
    pub model: String,
    pub bus: Bus,
    pub serial: Option<String>,
    pub location: Option<String>,
    pub records: Vec<&'static Kind>,
    pub disc: Option<Disc>,
    pub mount_points: Vec<String>,
}

impl Drive {
    #[must_use]
    pub fn as_disk(&self) -> Disk {
        Disk {
            id: self.id.clone(),
            path: self.path.clone(),
            model: self.model.clone(),
            serial: self.serial.clone(),
            size_bytes: 0,
            bus: self.bus,
            kind: DiskKind::Physical,
            removable_flag: true,
            logical_block_size: None,
            location: self.location.clone(),
            fs_type: None,
            holders: Vec::new(),
            partitions: vec![Partition {
                path: self.path.clone(),
                label: None,
                fs_type: None,
                size_bytes: 0,
                mount_points: self.mount_points.clone(),
                holders: Vec::new(),
                is_system_volume: false,
                is_active_esp: false,
            }],
        }
    }
}
