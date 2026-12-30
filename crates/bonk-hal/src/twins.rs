// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::collections::BTreeMap;

use crate::disk::Disk;

pub(crate) fn tell_apart(disks: &mut [Disk], place: impl Fn(&Disk) -> String) {
    let mut holders: BTreeMap<String, usize> = BTreeMap::new();
    for disk in disks.iter() {
        *holders.entry(disk.id.clone()).or_default() += 1;
    }
    for disk in disks.iter_mut() {
        if holders.get(&disk.id).is_some_and(|count| *count > 1) {
            disk.id = format!("{}-{}", disk.id, place(disk));
        }
    }
}

pub(crate) fn device_name(disk: &Disk) -> String {
    disk.path.trim_start_matches("/dev/").to_owned()
}
