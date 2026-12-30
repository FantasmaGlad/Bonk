// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

use bonk_core::format::Filesystem;
use bonk_hal::{Disk, Elevation, TargetIdentity, identify};

use super::PARTITION_LOOKS;
use crate::errors::Code;
use crate::job::target::{enumerate, map_open_target, reread_table};
use crate::job::types::{Deps, JobError, fail};

fn new_partitions(disk: &Disk, expected: &[u64]) -> Option<Vec<String>> {
    let sorted = |mut sizes: Vec<u64>| {
        sizes.sort_unstable();
        sizes
    };
    let shown = disk.partitions.iter().map(|p| p.size_bytes).collect();
    (sorted(shown) == sorted(expected.to_vec()))
        .then(|| disk.partitions.iter().map(|p| p.path.clone()).collect())
}

pub(in crate::job) fn partitions_appear(
    identity: &TargetIdentity,
    expected: &[u64],
    deps: &Deps<'_>,
) -> Result<bool, JobError> {
    for _ in 0..PARTITION_LOOKS {
        let disks = enumerate(deps)?;
        if identify(identity, &disks).is_ok_and(|disk| new_partitions(disk, expected).is_some()) {
            return Ok(true);
        }
        if (deps.io.cancelled)() {
            return Err(fail(
                Code::Cancelled,
                "cancelled while waiting for the partition",
            ));
        }
        (deps.io.pause)();
    }
    Ok(false)
}

pub(super) fn wait_for_filesystem(
    identity: &TargetIdentity,
    fs: Filesystem,
    deps: &Deps<'_>,
) -> Result<(), JobError> {
    for _ in 0..PARTITION_LOOKS {
        let disks = enumerate(deps)?;
        let found = identify(identity, &disks)
            .ok()
            .and_then(|disk| disk.partitions.first())
            .and_then(|partition| partition.fs_type.as_deref());
        if found == Some(fs.name()) {
            return Ok(());
        }
        if (deps.io.cancelled)() {
            return Err(fail(
                Code::Cancelled,
                "cancelled while waiting for the file system",
            ));
        }
        (deps.io.pause)();
    }
    Err(fail(
        Code::FormatFailed,
        format!("the system does not recognize {fs} on the new partition"),
    ))
}

pub(super) struct HostDisk<'a> {
    pub(super) identity: &'a TargetIdentity,
    pub(super) path: &'a str,
    pub(super) elevation: Elevation,
}

pub(super) fn hand_over_to_host(
    disk: &HostDisk<'_>,
    partition_bytes: u64,
    filesystem: Filesystem,
    label: Option<&str>,
    deps: &Deps<'_>,
) -> Result<(), JobError> {
    reread_table(Path::new(disk.path), disk.elevation, deps);
    let appeared = partitions_appear(disk.identity, &[partition_bytes], deps)?;
    if filesystem.is_native() {
        if !appeared {
            log::warn!(target: "bonk::write", "new partition not visible yet: unplug and replug the disk");
        }
        return Ok(());
    }
    let disks = enumerate(deps)?;
    let found = identify(disk.identity, &disks).map_err(map_open_target)?;
    let path = new_partitions(found, &[partition_bytes])
        .and_then(|paths| paths.into_iter().next())
        .ok_or_else(|| {
            fail(
                Code::FormatFailed,
                "the system does not show the new partition: nothing was formatted on it",
            )
        })?;
    (deps.io.format_partition)(Path::new(&path), filesystem, label, disk.elevation)
        .map_err(|e| fail(Code::FormatFailed, e))?;
    wait_for_filesystem(disk.identity, filesystem, deps)
}
