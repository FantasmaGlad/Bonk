// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use crate::disk::Bus;
use crate::enumerate::EnumerateError;

use super::mounts::{MountIndex, parse_mountinfo};
use super::sources::{canonical, list_dir, read_devnum, read_required, read_size};
use super::udev::{UdevRecord, load_udev};
use super::{LinuxRoots, model, natural_cmp, placed, stable_id};

#[derive(Debug)]
pub struct Device {
    pub id: String,
    pub path: String,
    pub model: String,
    pub bus: Bus,
    pub udev: UdevRecord,
    pub mount_points: Vec<String>,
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
    let mut found = Vec::new();
    for name in names {
        let dir = sys_block.join(&name);
        let devnum = read_devnum(&dir)?;
        let udev = load_udev(roots, &devnum)?;
        if !keep(&udev) {
            continue;
        }
        let (_, bus) = placed(&canonical_sys, &dir, &name)?;
        found.push(Device {
            id: stable_id(&udev, &name),
            path: format!("/dev/{name}"),
            model: model(&dir, &udev, &name),
            bus,
            mount_points: mounts.of(&devnum, &name),
            size_bytes: size(&dir, &name),
            udev,
        });
    }
    Ok(found)
}

fn size(dir: &Path, name: &str) -> Option<u64> {
    read_size(dir)
        .inspect_err(|error| {
            log::debug!(target: "bonk_hal::linux", device = name, error = error.to_string().as_str(); "size unknown");
        })
        .ok()
}
