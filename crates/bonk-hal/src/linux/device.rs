// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use crate::disk::{Bus, Disk, DiskKind};
use crate::enumerate::EnumerateError;
use crate::twins::tell_apart;

use super::mounts::{MountIndex, parse_mountinfo};
use super::sources::{canonical, list_dir, read_devnum, read_required, read_size};
use super::udev::{UdevRecord, load_udev};
use super::{
    LinuxRoots, location, model, natural_cmp, placed, serial, stable_id, whole_disk_volume,
};

#[derive(Debug)]
pub struct Device {
    pub disk: Disk,
    pub udev: UdevRecord,
    pub size_bytes: Option<u64>,
}

pub fn devices(
    roots: &LinuxRoots,
    keep: impl Fn(&UdevRecord) -> bool,
) -> Result<Vec<Device>, EnumerateError> {
    let mounts = parse_mountinfo(&read_required(&roots.proc.join("self/mountinfo"))?)?;
    let mounts = MountIndex::new(roots, &mounts);
    let canonical_sys = canonical(&roots.sys)?;
    let sys_block = roots.sys.join("block");
    let mut names = list_dir(&sys_block)?;
    names.sort_by(|a, b| natural_cmp(a, b));
    let (mut disks, mut media) = (Vec::new(), Vec::new());
    for name in names {
        let dir = sys_block.join(&name);
        let devnum = read_devnum(&dir)?;
        let udev = load_udev(roots, &devnum)?;
        if !keep(&udev) {
            continue;
        }
        let place = placed(&canonical_sys, &dir, &name)?;
        disks.push(described(
            &dir,
            &name,
            &udev,
            place,
            mounts.of(&devnum, &name),
        ));
        media.push((udev, size(&dir, &name)));
    }
    tell_apart(&mut disks);
    Ok(disks
        .into_iter()
        .zip(media)
        .map(|(disk, (udev, size_bytes))| Device {
            disk,
            udev,
            size_bytes,
        })
        .collect())
}

fn described(
    dir: &Path,
    name: &str,
    udev: &UdevRecord,
    (kind, bus): (DiskKind, Bus),
    mounts: Vec<String>,
) -> Disk {
    let path = format!("/dev/{name}");
    let mounted = Some(mounts).filter(|mounts| !mounts.is_empty());
    Disk {
        id: stable_id(udev, name),
        model: model(dir, udev, name),
        serial: serial(dir, udev),
        size_bytes: 0,
        bus,
        kind,
        removable_flag: true,
        logical_block_size: None,
        location: location(udev),
        fs_type: None,
        holders: Vec::new(),
        partitions: mounted
            .map(|mounts| whole_disk_volume(&path, udev, 0, mounts))
            .into_iter()
            .collect(),
        path,
    }
}

fn size(dir: &Path, name: &str) -> Option<u64> {
    read_size(dir)
        .inspect_err(|error| {
            log::debug!(target: "bonk_hal::linux", device = name, error = error.to_string().as_str(); "size unknown");
        })
        .ok()
}
