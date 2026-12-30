// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::collections::BTreeSet;

use crate::disk::Disk;
use crate::windows_facts::disk_number;

pub(crate) fn system_id(name: &str) -> String {
    format!("dev-{name}")
}

fn device_name(disk: &Disk) -> String {
    disk_number(&disk.path).map_or_else(
        || disk.path.trim_start_matches("/dev/").to_owned(),
        |number| number.to_string(),
    )
}

fn port(disk: &Disk) -> Option<&str> {
    disk.location.as_deref().filter(|port| !port.is_empty())
}

pub(crate) fn are_twins(disk: &Disk, other: &Disk) -> bool {
    other.kind == disk.kind && other.serial == disk.serial && other.size_bytes == disk.size_bytes
}

pub(crate) fn each_has_its_own_port(twins: &[&Disk]) -> bool {
    let ports: BTreeSet<&str> = twins
        .iter()
        .filter(|disk| disk.id != system_id(&device_name(disk)))
        .filter_map(|disk| port(disk))
        .collect();
    ports.len() == twins.len()
}

pub(crate) fn tell_apart(disks: &mut [Disk]) {
    mark_shared_ids(disks, |disk, sharing| match port(disk) {
        Some(port) => port.to_owned(),
        None if sharing.iter().all(|o| o.size_bytes != disk.size_bytes) => {
            disk.size_bytes.to_string()
        }
        None => device_name(disk),
    });
    mark_shared_ids(disks, |disk, _| device_name(disk));
}

fn mark_shared_ids(disks: &mut [Disk], mark: impl Fn(&Disk, &[&Disk]) -> String) {
    let ids: Vec<String> = disks
        .iter()
        .enumerate()
        .map(|(at, disk)| {
            let sharing: Vec<&Disk> = disks
                .iter()
                .enumerate()
                .filter(|(index, other)| *index != at && other.id == disk.id)
                .map(|(_, other)| other)
                .collect();
            if sharing.is_empty() {
                disk.id.clone()
            } else {
                format!("{}-{}", disk.id, mark(disk, &sharing))
            }
        })
        .collect();
    for (disk, id) in disks.iter_mut().zip(ids) {
        disk.id = id;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::{Bus, DiskKind};

    fn key(path: &str, size_bytes: u64, location: Option<&str>) -> Disk {
        Disk {
            id: "usb-S1".to_owned(),
            path: path.to_owned(),
            model: "Key".to_owned(),
            serial: Some("S1".to_owned()),
            size_bytes,
            bus: Bus::Usb,
            kind: DiskKind::Physical,
            removable_flag: true,
            logical_block_size: None,
            location: location.map(str::to_owned),
            fs_type: None,
            holders: Vec::new(),
            partitions: Vec::new(),
        }
    }

    fn told_apart(mut disks: Vec<Disk>) -> Vec<String> {
        tell_apart(&mut disks);
        disks.into_iter().map(|disk| disk.id).collect()
    }

    #[test]
    fn the_port_comes_first_and_the_system_name_last() {
        assert_eq!(told_apart(vec![key("/dev/da0", 8, None)]), ["usb-S1"]);
        assert_eq!(
            told_apart(vec![
                key("/dev/da0", 8, Some("left")),
                key("/dev/da1", 8, Some("right"))
            ]),
            ["usb-S1-left", "usb-S1-right"]
        );
        assert_eq!(
            told_apart(vec![key("/dev/da0", 8, None), key("/dev/da1", 8, Some(""))]),
            ["usb-S1-da0", "usb-S1-da1"]
        );
        assert_eq!(
            told_apart(vec![
                key(r"\\.\PhysicalDrive1", 8, None),
                key(r"\\.\PhysicalDrive2", 8, None)
            ]),
            ["usb-S1-1", "usb-S1-2"]
        );
    }

    #[test]
    fn two_disks_said_to_be_on_one_port_keep_an_identifier_each() {
        assert_eq!(
            told_apart(vec![
                key("/dev/da0", 8, Some("hub")),
                key("/dev/da1", 8, Some("hub"))
            ]),
            ["usb-S1-hub-da0", "usb-S1-hub-da1"]
        );
    }

    #[test]
    fn without_a_port_the_size_is_steadier_than_the_system_name() {
        assert_eq!(
            told_apart(vec![
                key("/dev/da0", 8, None),
                key("/dev/da1", 16, None),
                key("/dev/da2", 16, None)
            ]),
            ["usb-S1-8", "usb-S1-da1", "usb-S1-da2"]
        );
    }
}
