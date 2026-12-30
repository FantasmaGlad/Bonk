// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt;

use crate::disk::Disk;
use crate::image::Access;
use crate::safety::{Eligibility, FilterOptions, evaluate};
use crate::twins::{are_twins, each_has_its_own_port};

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
    Indistinct(String),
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
            Self::Indistinct(id) => write!(
                f,
                "another connected disk looks the same as '{id}' and the system does not tell their ports apart: unplug the other disk, then choose the target again"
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

fn named<'a>(id: &str, disks: &'a [Disk]) -> Result<(&'a Disk, Vec<&'a Disk>), OpenTargetError> {
    let (mut carrying, mut others): (Vec<&Disk>, Vec<&Disk>) =
        disks.iter().partition(|disk| disk.id == id);
    let disk = carrying
        .pop()
        .ok_or_else(|| OpenTargetError::NotFound(id.to_owned()))?;
    others.append(&mut carrying);
    refuse_shared_id(disk, &others)?;
    Ok((disk, others))
}

fn refuse_shared_id(disk: &Disk, others: &[&Disk]) -> Result<(), OpenTargetError> {
    if others.iter().any(|other| other.id == disk.id) {
        return Err(OpenTargetError::Indistinct(disk.id.clone()));
    }
    Ok(())
}

fn same_disk(
    expected: &TargetIdentity,
    disk: &Disk,
    others: &[&Disk],
    access: Access,
) -> Result<(), OpenTargetError> {
    refuse_shared_id(disk, others)?;
    let mut twins: Vec<&Disk> = others
        .iter()
        .copied()
        .filter(|other| are_twins(disk, other))
        .collect();
    let has_a_twin = !twins.is_empty();
    twins.push(disk);
    if has_a_twin && access == Access::ReadWrite && !each_has_its_own_port(&twins) {
        return Err(OpenTargetError::Indistinct(disk.id.clone()));
    }
    let actual = TargetIdentity::from(disk);
    if actual != *expected || (has_a_twin && actual.location != expected.location) {
        return Err(OpenTargetError::IdentityChanged {
            expected: Box::new(expected.clone()),
            actual: Box::new(actual),
        });
    }
    Ok(())
}

pub fn identify<'a>(
    expected: &TargetIdentity,
    disks: &'a [Disk],
) -> Result<&'a Disk, OpenTargetError> {
    let (disk, others) = named(&expected.id, disks)?;
    same_disk(expected, disk, &others, Access::ReadWrite)?;
    Ok(disk)
}

fn allowed(disk: &Disk, options: FilterOptions) -> Result<(), OpenTargetError> {
    let verdict = evaluate(disk, options);
    if verdict.is_writable() {
        Ok(())
    } else {
        Err(OpenTargetError::Refused(verdict))
    }
}

pub fn pick<'a>(
    id: &str,
    disks: &'a [Disk],
    options: FilterOptions,
    access: Access,
) -> Result<&'a Disk, OpenTargetError> {
    let (disk, _) = named(id, disks)?;
    reverify(&TargetIdentity::from(disk), disks, options, access)
}

pub fn reverify<'a>(
    expected: &TargetIdentity,
    disks: &'a [Disk],
    options: FilterOptions,
    access: Access,
) -> Result<&'a Disk, OpenTargetError> {
    let (disk, others) = named(&expected.id, disks)?;
    allowed(disk, options)?;
    same_disk(expected, disk, &others, access)?;
    Ok(disk)
}

pub fn reverify_held(
    expected: &TargetIdentity,
    disk: &Disk,
    others: &[Disk],
    options: FilterOptions,
    access: Access,
) -> Result<(), OpenTargetError> {
    allowed(disk, options)?;
    same_disk(expected, disk, &others.iter().collect::<Vec<_>>(), access)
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
            reverify(
                &expected,
                &[moved.clone()],
                FilterOptions::default(),
                Access::ReadWrite
            ),
            Err(OpenTargetError::IdentityChanged { .. })
        ));
        assert!(
            reverify(
                &expected,
                &[first],
                FilterOptions::default(),
                Access::ReadWrite
            )
            .is_ok()
        );
        let mut with_serial = usb();
        with_serial.location = Some("a".to_owned());
        let expected = TargetIdentity::from(&with_serial);
        with_serial.location = Some("b".to_owned());
        assert!(
            reverify(
                &expected,
                &[with_serial],
                FilterOptions::default(),
                Access::ReadWrite
            )
            .is_ok()
        );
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
        assert!(
            reverify(
                &expected,
                &before,
                FilterOptions::default(),
                Access::ReadWrite
            )
            .is_ok()
        );
        let renumbered = [
            placed("usb-a-1", r"\\.\PhysicalDrive1", "right"),
            placed("usb-a-2", r"\\.\PhysicalDrive2", "left"),
        ];
        assert!(matches!(
            reverify(
                &expected,
                &renumbered,
                FilterOptions::default(),
                Access::ReadWrite
            ),
            Err(OpenTargetError::IdentityChanged { .. })
        ));
    }

    fn key(id: &str, path: &str, serial: Option<&str>, location: Option<&str>) -> Disk {
        Disk {
            id: id.to_owned(),
            path: path.to_owned(),
            serial: serial.map(str::to_owned),
            location: location.map(str::to_owned),
            partitions: Vec::new(),
            ..usb()
        }
    }

    fn checked(disks: &[Disk], access: Access) -> Vec<Result<(), OpenTargetError>> {
        disks
            .iter()
            .map(|disk| {
                let expected = TargetIdentity::from(disk);
                reverify(&expected, disks, FilterOptions::default(), access).map(|_| ())
            })
            .collect()
    }

    fn are_refused(disks: &[Disk], access: Access) -> bool {
        checked(disks, access)
            .iter()
            .all(|result| matches!(result, Err(OpenTargetError::Indistinct(_))))
    }

    #[test]
    fn twins_are_written_only_when_each_has_a_port_of_its_own() {
        for serial in [Some("S1"), None] {
            let pair = |left, right| {
                [
                    key("usb-a-1", "/dev/sdb", serial, left),
                    key("usb-a-2", "/dev/sdc", serial, right),
                ]
            };
            for (left, right) in [
                (None, None),
                (Some("left"), None),
                (None, Some("right")),
                (Some("same"), Some("same")),
            ] {
                let twins = pair(left, right);
                assert!(
                    are_refused(&twins, Access::ReadWrite),
                    "{serial:?} {left:?} {right:?}"
                );
                assert!(checked(&twins, Access::ReadOnly).iter().all(Result::is_ok));
            }
            let placed = pair(Some("left"), Some("right"));
            assert!(
                checked(&placed, Access::ReadWrite)
                    .iter()
                    .all(Result::is_ok)
            );
            let mut larger = pair(None, None);
            larger[1].size_bytes *= 2;
            assert!(
                checked(&larger, Access::ReadWrite)
                    .iter()
                    .all(Result::is_ok)
            );
        }
        let strangers = [
            key("usb-a", "/dev/sdb", Some("S1"), None),
            key("usb-b", "/dev/sdc", Some("S2"), None),
        ];
        assert!(
            checked(&strangers, Access::ReadWrite)
                .iter()
                .all(Result::is_ok)
        );
    }

    #[test]
    fn a_disk_of_another_nature_is_no_twin() {
        for kind in [DiskKind::Loop, DiskKind::Zram, DiskKind::HostVirtual] {
            let disks = [
                key("usb-a", "/dev/sdb", None, Some("left")),
                Disk {
                    kind,
                    ..key("dev-loop0", "/dev/loop0", None, None)
                },
            ];
            assert!(
                checked(&disks[..], Access::ReadWrite)[0].is_ok(),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn an_identifier_carried_by_two_disks_names_neither() {
        let mut disks = [
            key("usb-a", "/dev/sdb", Some("S1"), Some("left")),
            key("usb-a", "/dev/sdc", Some("S1"), Some("right")),
        ];
        disks[1].size_bytes *= 2;
        for access in [Access::ReadOnly, Access::ReadWrite] {
            assert!(are_refused(&disks, access));
        }
        assert!(matches!(
            pick("usb-a", &disks, FilterOptions::default(), Access::ReadOnly),
            Err(OpenTargetError::Indistinct(id)) if id == "usb-a"
        ));
        let expected = TargetIdentity::from(&disks[0]);
        assert!(matches!(
            reverify_held(
                &expected,
                &disks[0],
                &disks[1..],
                FilterOptions::default(),
                Access::ReadOnly
            ),
            Err(OpenTargetError::Indistinct(_))
        ));
    }

    #[test]
    fn an_identifier_made_of_the_system_name_is_not_written_beside_a_twin() {
        let mut disks = [
            key("dev-sdb", "/dev/sdb", None, Some("left")),
            key("dev-sdc", "/dev/sdc", None, Some("right")),
        ];
        assert!(are_refused(&disks, Access::ReadWrite));
        disks[1].size_bytes *= 2;
        assert!(checked(&disks, Access::ReadWrite).iter().all(Result::is_ok));
    }

    #[test]
    fn a_refused_twin_says_which_disk_to_unplug() {
        let refusal = OpenTargetError::Indistinct("usb-a".to_owned()).to_string();
        assert!(refusal.contains("usb-a"), "{refusal}");
        assert!(refusal.contains("unplug the other disk"), "{refusal}");
    }

    #[test]
    fn offered_and_unchanged_target_passes() -> Result<(), OpenTargetError> {
        let disks = vec![usb()];
        let found = reverify(
            &TargetIdentity::from(&disks[0]),
            &disks,
            FilterOptions::default(),
            Access::ReadWrite,
        )?;
        assert_eq!(found.id, "usb-a");
        Ok(())
    }

    #[test]
    fn unplugged_disk_is_not_found() {
        let expected = TargetIdentity::from(&usb());
        let error = reverify(&expected, &[], FilterOptions::default(), Access::ReadWrite).err();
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
            let error = reverify(
                &expected,
                &disks,
                FilterOptions::default(),
                Access::ReadWrite,
            )
            .err();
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
            reverify(
                &expected,
                &disks,
                FilterOptions::default(),
                Access::ReadWrite
            ),
            Err(OpenTargetError::Refused(Eligibility::Excluded { .. }))
        ));
        let internal = disk("sata-x", "S9", 1 << 33, Bus::Sata, vec![]);
        let expected = TargetIdentity::from(&internal);
        let disks = vec![internal];
        assert!(matches!(
            reverify(
                &expected,
                &disks,
                FilterOptions::default(),
                Access::ReadWrite
            ),
            Err(OpenTargetError::Refused(Eligibility::Hidden { .. }))
        ));
        let with_internal = FilterOptions {
            show_internal: true,
            ..FilterOptions::default()
        };
        assert!(reverify(&expected, &disks, with_internal, Access::ReadWrite).is_ok());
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
