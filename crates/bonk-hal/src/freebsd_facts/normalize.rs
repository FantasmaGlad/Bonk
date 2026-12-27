// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::collections::BTreeMap;

use super::{RawFacts, RawGeom, RawProvider, SOURCE};
use crate::disk::{Bus, Disk, DiskKind, Partition};
use crate::enumerate::EnumerateError;

const NOT_HOLDERS: [&str; 8] = [
    "DISK",
    "MD",
    "PART",
    "LABEL",
    "VFS",
    "SWAP",
    "ZFS::VDEV",
    "DEV",
];

const CONTROLLERS: [(&str, Bus); 10] = [
    ("umass-sim", Bus::Usb),
    ("ahcich", Bus::Sata),
    ("ata", Bus::Sata),
    ("siisch", Bus::Sata),
    ("mvsch", Bus::Sata),
    ("nvme", Bus::Nvme),
    ("mps", Bus::Scsi),
    ("mpr", Bus::Scsi),
    ("isp", Bus::Scsi),
    ("mrsas", Bus::Scsi),
];

const TYPE_SIGNATURES: [(&str, &str); 2] =
    [("freebsd-swap", "swap"), ("freebsd-zfs", "zfs_member")];

fn driver(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit())
}

struct Index<'a> {
    facts: &'a RawFacts,
    owners: BTreeMap<&'a str, (&'a RawGeom, &'a RawProvider)>,
}

#[derive(Default)]
struct Usage {
    mounts: BTreeMap<String, Vec<String>>,
    signatures: BTreeMap<String, String>,
    holders: BTreeMap<String, Vec<String>>,
}

impl<'a> Index<'a> {
    fn new(facts: &'a RawFacts) -> Self {
        let owners = facts
            .geoms
            .iter()
            .flat_map(|geom| {
                geom.providers
                    .iter()
                    .map(move |p| (p.name.as_str(), (geom, p)))
            })
            .collect();
        Self { facts, owners }
    }

    fn class(&self, name: &str) -> Option<&'a str> {
        self.owners.get(name).map(|(geom, _)| geom.class.as_str())
    }

    fn leaves(&self, name: &str, depth: usize) -> Vec<String> {
        match self.owners.get(name) {
            Some((geom, _)) if ["DISK", "MD", "PART"].contains(&geom.class.as_str()) => {
                vec![name.to_owned()]
            }
            Some((geom, _)) if depth < 16 => geom
                .consumes
                .iter()
                .flat_map(|consumed| self.leaves(consumed, depth + 1))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn root_disk(&self, partition: &str, depth: usize) -> Option<&'a str> {
        let (geom, _) = self.owners.get(partition)?;
        let parent = geom.consumes.first()?;
        match self.class(parent)? {
            "DISK" | "MD" => self
                .owners
                .get(parent.as_str())
                .map(|(_, p)| p.name.as_str()),
            "PART" if depth < 16 => self.root_disk(parent, depth + 1),
            _ => None,
        }
    }

    fn partitions_of(&self, disk: &str) -> Vec<&'a RawProvider> {
        self.facts
            .geoms
            .iter()
            .filter(|geom| geom.class == "PART")
            .flat_map(|geom| &geom.providers)
            .filter(|p| self.root_disk(&p.name, 0) == Some(disk))
            .collect()
    }

    fn usage(&self) -> Usage {
        let mut usage = Usage::default();
        for mount in &self.facts.mounts {
            if let Some(device) = mount.from.strip_prefix("/dev/") {
                for leaf in self.leaves(device, 0) {
                    usage.mounts.entry(leaf).or_default().push(mount.on.clone());
                }
            }
        }
        for geom in &self.facts.geoms {
            let signature = match geom.class.as_str() {
                "SWAP" => Some("swap"),
                "ZFS::VDEV" => Some("zfs_member"),
                _ => None,
            };
            let holders: Vec<String> = if geom.providers.is_empty() {
                vec![geom.name.clone()]
            } else {
                geom.providers.iter().map(|p| p.name.clone()).collect()
            };
            for leaf in geom.consumes.iter().flat_map(|c| self.leaves(c, 0)) {
                if let Some(signature) = signature {
                    usage.signatures.insert(leaf, signature.to_owned());
                } else if !NOT_HOLDERS.contains(&geom.class.as_str()) {
                    usage
                        .holders
                        .entry(leaf)
                        .or_default()
                        .extend(holders.iter().cloned());
                }
            }
        }
        usage
    }

    fn holds_root(&self, usage: &Usage) -> bool {
        match self.facts.mounts.iter().find(|mount| mount.on == "/") {
            Some(root) if root.fs == "zfs" => usage.signatures.values().any(|s| s == "zfs_member"),
            Some(root) => root
                .from
                .strip_prefix("/dev/")
                .is_some_and(|device| !self.leaves(device, 0).is_empty()),
            None => false,
        }
    }
}

fn signature(usage: &Usage, provider: &RawProvider) -> Option<String> {
    usage.signatures.get(&provider.name).cloned().or_else(|| {
        let kind = provider.kind.as_deref()?;
        TYPE_SIGNATURES
            .iter()
            .find(|(known, _)| *known == kind)
            .map(|(_, signature)| (*signature).to_owned())
    })
}

fn partition_of(usage: &Usage, provider: &RawProvider) -> Partition {
    let mount_points = usage
        .mounts
        .get(&provider.name)
        .cloned()
        .unwrap_or_default();
    Partition {
        path: format!("/dev/{}", provider.name),
        label: provider.label.clone(),
        fs_type: signature(usage, provider),
        size_bytes: provider.size_bytes,
        is_system_volume: mount_points.iter().any(|mount| mount == "/"),
        mount_points,
        holders: usage
            .holders
            .get(&provider.name)
            .cloned()
            .unwrap_or_default(),
        is_active_esp: false,
    }
}

fn placement(facts: &RawFacts, geom: &RawGeom, name: &str) -> (Bus, DiskKind, Option<String>) {
    if geom.class == "MD" {
        return (Bus::Virtual, DiskKind::Loop, None);
    }
    match driver(name) {
        "vtbd" | "xbd" => return (Bus::Virtual, DiskKind::HostVirtual, None),
        "nvd" => return (Bus::Nvme, DiskKind::Physical, None),
        _ => {}
    }
    let Some(attachment) = facts.attachments.iter().find(|a| a.device == name) else {
        return (Bus::Unknown, DiskKind::Physical, None);
    };
    let location = Some(attachment.controller.clone());
    match driver(&attachment.controller) {
        "vtscsi" => (Bus::Virtual, DiskKind::HostVirtual, location),
        controller => {
            let bus = CONTROLLERS
                .iter()
                .find(|(known, _)| *known == controller)
                .map_or(Bus::Unknown, |(_, bus)| *bus);
            (bus, DiskKind::Physical, location)
        }
    }
}

fn is_listed(geom: &RawGeom, provider: &RawProvider) -> bool {
    match geom.class.as_str() {
        "DISK" => driver(&provider.name) != "cd",
        "MD" => provider.kind.as_deref() == Some("vnode"),
        _ => false,
    }
}

fn stable_id(provider: &RawProvider, bus: Bus) -> String {
    let bus = crate::describe::bus_label(bus, crate::lang::Lang::En);
    let id = match (&provider.ident, &provider.descr) {
        (Some(ident), _) => format!("{bus}-{ident}"),
        (None, Some(descr)) => format!("{bus}-{descr}-{}", provider.size_bytes),
        (None, None) => format!("{bus}-{}-{}", provider.name, provider.size_bytes),
    };
    id.split_whitespace().collect::<Vec<_>>().join("_")
}

fn disk_of(index: &Index<'_>, usage: &Usage, geom: &RawGeom, provider: &RawProvider) -> Disk {
    let (bus, kind, location) = placement(index.facts, geom, &provider.name);
    let raw = index.partitions_of(&provider.name);
    let mut partitions: Vec<Partition> = raw.iter().map(|p| partition_of(usage, p)).collect();
    if partitions.is_empty() && usage.mounts.contains_key(&provider.name) {
        partitions.push(partition_of(usage, provider));
    }
    if partitions.iter().any(|p| p.is_system_volume) {
        for (partition, raw) in partitions.iter_mut().zip(&raw) {
            partition.is_active_esp = raw.kind.as_deref() == Some("efi");
        }
    }
    Disk {
        id: stable_id(provider, bus),
        path: format!("/dev/{}", provider.name),
        model: provider.descr.clone().unwrap_or_default(),
        serial: provider.ident.clone(),
        size_bytes: provider.size_bytes,
        bus,
        kind,
        removable_flag: false,
        logical_block_size: Some(provider.sector_size),
        location,
        fs_type: signature(usage, provider),
        holders: usage
            .holders
            .get(&provider.name)
            .cloned()
            .unwrap_or_default(),
        partitions,
    }
}

pub fn normalize(facts: &RawFacts) -> Result<Vec<Disk>, EnumerateError> {
    let index = Index::new(facts);
    let usage = index.usage();
    if !index.holds_root(&usage) {
        return Err(EnumerateError::Malformed {
            what: SOURCE.to_owned(),
            detail: "no disk holds the root file system".to_owned(),
        });
    }
    let mut disks: Vec<Disk> = facts
        .geoms
        .iter()
        .flat_map(|geom| geom.providers.iter().map(move |p| (geom, p)))
        .filter(|(geom, provider)| is_listed(geom, provider))
        .map(|(geom, provider)| disk_of(&index, &usage, geom, provider))
        .collect();
    let ids: Vec<String> = disks.iter().map(|d| d.id.clone()).collect();
    for disk in &mut disks {
        if ids.iter().filter(|id| **id == disk.id).count() > 1 {
            disk.id = format!("{}-{}", disk.id, disk.path.trim_start_matches("/dev/"));
        }
    }
    Ok(disks)
}
