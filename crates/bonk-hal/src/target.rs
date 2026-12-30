// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt;

use crate::disk::Disk;
use crate::safety::{Eligibility, FilterOptions, evaluate};

#[derive(Debug, Clone)]
pub struct TargetIdentity {
    pub id: String,
    pub serial: Option<String>,
    pub size_bytes: u64,
    pub location: Option<String>,
}

impl From<&Disk> for TargetIdentity {
    fn from(disk: &Disk) -> Self {
        Self {
            id: disk.id.clone(),
            serial: disk.serial.clone(),
            size_bytes: disk.size_bytes,
            location: disk.location.clone(),
        }
    }
}

impl PartialEq for TargetIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.serial == other.serial
            && self.size_bytes == other.size_bytes
            && (self.serial.is_some() || self.location == other.location)
    }
}

impl Eq for TargetIdentity {}

#[derive(Debug)]
pub enum OpenTargetError {
    NotFound(String),
    Refused(Eligibility),
    IdentityChanged {
        expected: Box<TargetIdentity>,
        actual: Box<TargetIdentity>,
    },
    Unmount(String),
}

impl fmt::Display for OpenTargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(id) => write!(f, "disk not found: '{id}'"),
            Self::Refused(verdict) => write!(
                f,
                "{}",
                crate::describe::state_label(verdict, crate::lang::Lang::En)
            ),
            Self::IdentityChanged { expected, actual } => write!(
                f,
                "the disk changed: expected {} (serial {:?}, {} bytes), found {} (serial {:?}, {} bytes)",
                expected.id,
                expected.serial,
                expected.size_bytes,
                actual.id,
                actual.serial,
                actual.size_bytes
            ),
            Self::Unmount(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for OpenTargetError {}

fn has_a_twin(disk: &Disk, disks: &[Disk]) -> bool {
    disks.iter().any(|other| {
        other.path != disk.path
            && other.serial == disk.serial
            && other.size_bytes == disk.size_bytes
    })
}

pub fn reverify<'a>(
    expected: &TargetIdentity,
    disks: &'a [Disk],
    options: FilterOptions,
) -> Result<&'a Disk, OpenTargetError> {
    let disk = disks
        .iter()
        .find(|disk| disk.id == expected.id)
        .ok_or_else(|| OpenTargetError::NotFound(expected.id.clone()))?;
    let verdict = evaluate(disk, options);
    if !verdict.is_writable() {
        return Err(OpenTargetError::Refused(verdict));
    }
    let actual = TargetIdentity::from(disk);
    let moved = has_a_twin(disk, disks) && actual.location != expected.location;
    if actual != *expected || moved {
        return Err(OpenTargetError::IdentityChanged {
            expected: Box::new(expected.clone()),
            actual: Box::new(actual),
        });
    }
    Ok(disk)
}

#[must_use]
pub fn mount_points(disk: &Disk) -> Vec<String> {
    let mut mounts: Vec<String> = disk
        .partitions
        .iter()
        .flat_map(|partition| partition.mount_points.iter().cloned())
        .collect();
    mounts.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    mounts.dedup();
    mounts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::{Bus, DiskKind, Partition};

    fn part(path: &str, mounts: &[&str], system: bool) -> Partition {
        Partition {
            path: path.to_owned(),
            label: None,
            fs_type: Some("vfat".to_owned()),
            size_bytes: 1 << 30,
            mount_points: mounts.iter().map(|m| (*m).to_owned()).collect(),
            holders: vec![],
            is_system_volume: system,
            is_active_esp: false,
        }
    }

    fn disk(id: &str, serial: &str, size: u64, bus: Bus, partitions: Vec<Partition>) -> Disk {
        Disk {
            id: id.to_owned(),
            path: "/dev/sdb".to_owned(),
            model: "Key".to_owned(),
            serial: Some(serial.to_owned()),
            size_bytes: size,
            bus,
            kind: DiskKind::Physical,
            removable_flag: true,
            logical_block_size: None,
            location: None,
            fs_type: None,
            holders: vec![],
            partitions,
        }
    }

    fn usb() -> Disk {
        disk(
            "usb-a",
            "S1",
            1 << 33,
            Bus::Usb,
            vec![part("/dev/sdb1", &["/run/media/u/A"], false)],
        )
    }

    #[test]
    fn without_serial_the_location_tells_two_identical_keys_apart() {
        let mut first = usb();
        first.serial = None;
        first.location = Some("pci-0000:05:00.3-usb-0:1:1.0".to_owned());
        let mut moved = first.clone();
        moved.location = Some("pci-0000:05:00.3-usb-0:2:1.0".to_owned());
        let expected = TargetIdentity::from(&first);
        assert!(matches!(
            reverify(&expected, &[moved.clone()], FilterOptions::default()),
            Err(OpenTargetError::IdentityChanged { .. })
        ));
        assert!(reverify(&expected, &[first], FilterOptions::default()).is_ok());
        let mut with_serial = usb();
        with_serial.location = Some("a".to_owned());
        let expected = TargetIdentity::from(&with_serial);
        with_serial.location = Some("b".to_owned());
        assert!(reverify(&expected, &[with_serial], FilterOptions::default()).is_ok());
    }

    #[test]
    fn beside_a_twin_the_location_counts_even_with_a_serial() {
        let placed = |id: &str, path: &str, location: &str| {
            let mut key = usb();
            id.clone_into(&mut key.id);
            path.clone_into(&mut key.path);
            key.location = Some(location.to_owned());
            key
        };
        let before = [
            placed("usb-a-1", r"\\.\PhysicalDrive1", "left"),
            placed("usb-a-2", r"\\.\PhysicalDrive2", "right"),
        ];
        let expected = TargetIdentity::from(&before[0]);
        assert!(reverify(&expected, &before, FilterOptions::default()).is_ok());
        let renumbered = [
            placed("usb-a-1", r"\\.\PhysicalDrive1", "right"),
            placed("usb-a-2", r"\\.\PhysicalDrive2", "left"),
        ];
        assert!(matches!(
            reverify(&expected, &renumbered, FilterOptions::default()),
            Err(OpenTargetError::IdentityChanged { .. })
        ));
    }

    #[test]
    fn offered_and_unchanged_target_passes() -> Result<(), OpenTargetError> {
        let disks = vec![usb()];
        let found = reverify(
            &TargetIdentity::from(&disks[0]),
            &disks,
            FilterOptions::default(),
        )?;
        assert_eq!(found.id, "usb-a");
        Ok(())
    }

    #[test]
    fn unplugged_disk_is_not_found() {
        let expected = TargetIdentity::from(&usb());
        let error = reverify(&expected, &[], FilterOptions::default()).err();
        assert!(matches!(error, Some(OpenTargetError::NotFound(id)) if id == "usb-a"));
    }

    #[test]
    fn disk_replaced_by_another_with_the_same_id_is_refused() {
        let expected = TargetIdentity::from(&usb());
        for replaced in [
            disk("usb-a", "S2", 1 << 33, Bus::Usb, vec![]),
            disk("usb-a", "S1", 1 << 34, Bus::Usb, vec![]),
        ] {
            let disks = vec![replaced];
            let error = reverify(&expected, &disks, FilterOptions::default()).err();
            assert!(
                matches!(error, Some(OpenTargetError::IdentityChanged { .. })),
                "{error:?}"
            );
        }
    }

    #[test]
    fn disk_that_became_forbidden_is_refused_even_with_the_same_identity() {
        let expected = TargetIdentity::from(&usb());
        let mut now = usb();
        now.partitions = vec![part("/dev/sdb1", &["/mnt/key"], false)];
        let disks = vec![now];
        assert!(matches!(
            reverify(&expected, &disks, FilterOptions::default()),
            Err(OpenTargetError::Refused(Eligibility::Excluded { .. }))
        ));
        let internal = disk("sata-x", "S9", 1 << 33, Bus::Sata, vec![]);
        let expected = TargetIdentity::from(&internal);
        let disks = vec![internal];
        assert!(matches!(
            reverify(&expected, &disks, FilterOptions::default()),
            Err(OpenTargetError::Refused(Eligibility::Hidden { .. }))
        ));
        let with_internal = FilterOptions {
            show_internal: true,
            ..FilterOptions::default()
        };
        assert!(reverify(&expected, &disks, with_internal).is_ok());
    }

    #[test]
    fn repeated_mount_point_is_unmounted_once() {
        let mut d = usb();
        d.partitions = vec![
            part("/dev/sdb1", &["/media/a"], false),
            part("/dev/sdb2", &["/media/b"], false),
            part("/dev/sdb3", &["/media/a"], false),
        ];
        assert_eq!(mount_points(&d), ["/media/a", "/media/b"]);
    }

    #[test]
    fn mount_points_from_deepest_to_shallowest() {
        let mut d = usb();
        d.partitions = vec![
            part("/dev/sdb1", &["/run/media/u/A"], false),
            part("/dev/sdb2", &["/run/media/u/A/sub", "/media/x"], false),
        ];
        assert_eq!(
            mount_points(&d),
            ["/run/media/u/A/sub", "/run/media/u/A", "/media/x"]
        );
    }
}
