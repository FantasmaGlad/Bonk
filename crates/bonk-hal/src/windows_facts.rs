// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::disk::{Bus, Disk, DiskKind, Partition};
use crate::enumerate::{EnumerateError, SourceRead};
use crate::redact;
use crate::safety::Exclusion;
use crate::twins::tell_apart;

pub const SOURCE: &str = "windows:facts";

const GPT_ESP: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";
const GPT_LDM: [&str; 2] = [
    "5808c8aa-7e8f-42e0-85d2-e1e90434cfb3",
    "af9b60a0-1431-4f62-bc68-3311714a69ad",
];
const GPT_SPACES: &str = "e75caf8f-f680-4cee-afa3-b001e56efc2d";
const MBR_ESP: u8 = 0xEF;
const MBR_LDM: u8 = 0x42;

/// What Windows says of its disks and volumes, uninterpreted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WindowsFacts {
    /// `%SystemDrive%`, such as `C:`.
    pub system_drive: Option<String>,
    /// Partition the firmware starts Windows from, such as `\Device\HarddiskVolume1`: it can be on
    /// another disk than the system drive.
    #[serde(default)]
    pub system_partition: Option<String>,
    pub disks: Vec<RawDisk>,
    pub volumes: Vec<RawVolume>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawDisk {
    /// `N` of `\\.\PhysicalDriveN`.
    pub number: u32,
    /// `STORAGE_BUS_TYPE` value.
    pub bus_type: i32,
    pub removable: bool,
    pub vendor: Option<String>,
    pub product: Option<String>,
    pub serial: Option<String>,
    pub size_bytes: u64,
    /// Bytes per logical sector, from the disk geometry.
    #[serde(default)]
    pub block_size: Option<u32>,
    /// Device instance path. Survives a rewrite, unlike anything in the table, and a replug, unlike the
    /// number.
    pub instance: Option<String>,
    pub partitions: Vec<RawPartition>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawPartition {
    pub number: u32,
    pub offset: u64,
    pub size_bytes: u64,
    pub gpt_type: Option<String>,
    pub mbr_type: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawVolume {
    /// `\\?\Volume{...}\`.
    pub name: String,
    /// Kernel name, such as `\Device\HarddiskVolume3`.
    #[serde(default)]
    pub device: Option<String>,
    pub mount_points: Vec<String>,
    /// Filesystem name as Windows gives it (`NTFS`, `FAT32`...).
    pub file_system: Option<String>,
    pub label: Option<String>,
    pub extents: Vec<RawExtent>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawExtent {
    pub disk: u32,
    pub offset: u64,
}

fn bus_of(bus_type: i32) -> (Bus, DiskKind) {
    let bus = match bus_type {
        7 => Bus::Usb,
        12 | 13 => Bus::Sd,
        2 | 3 | 11 => Bus::Sata,
        17 => Bus::Nvme,
        1 | 6 | 8 | 9 | 10 => Bus::Scsi,
        14 | 15 => return (Bus::Virtual, DiskKind::HostVirtual),
        _ => Bus::Unknown,
    };
    (bus, DiskKind::Physical)
}

fn signature_of(partition: &RawPartition) -> Option<&'static str> {
    let gpt = partition.gpt_type.as_deref();
    if gpt.is_some_and(|t| GPT_LDM.contains(&t)) || partition.mbr_type == Some(MBR_LDM) {
        return Some("ldm_member");
    }
    (gpt == Some(GPT_SPACES)).then_some("storage_spaces_member")
}

fn is_esp(partition: &RawPartition) -> bool {
    partition.gpt_type.as_deref() == Some(GPT_ESP) || partition.mbr_type == Some(MBR_ESP)
}

fn file_system_name(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "fat" | "fat32" => "vfat".to_owned(),
        other => other.to_owned(),
    }
}

fn is_on_drive(mount: &str, drive: &str) -> bool {
    mount
        .get(..drive.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(drive))
        && matches!(&mount[drive.len()..], "" | "\\" | "/")
}

fn instance_id(instance: &str) -> String {
    let path = instance.strip_prefix(r"\\?\").unwrap_or(instance);
    lowered(path.rsplit_once("#{").map_or(path, |(head, _)| head))
}

#[must_use]
pub fn lowered(text: &str) -> String {
    text.to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

fn follows_the_port(instance: &str) -> bool {
    let is_hex = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_hexdigit());
    let mut parts = instance
        .trim_start_matches(r"\\?\")
        .split('#')
        .nth(2)
        .unwrap_or_default()
        .split('&');
    parts
        .next()
        .is_some_and(|level| level.len() == 1 && is_hex(level))
        && parts.next().is_some_and(is_hex)
        && parts.next().is_some_and(is_hex)
}

fn stable_id(disk: &RawDisk, bus: Bus) -> String {
    let base = match (&disk.serial, &disk.instance) {
        (Some(serial), _) => format!(
            "{}-{serial}",
            crate::describe::bus_label(bus, crate::lang::Lang::En)
        ),
        (None, Some(instance)) => format!("disk-{}", instance_id(instance)),
        (None, None) => format!("physicaldrive{}", disk.number),
    };
    base.split_whitespace().collect::<Vec<_>>().join("_")
}

pub fn normalize(facts: &WindowsFacts) -> Result<Vec<Disk>, EnumerateError> {
    let malformed = |detail: &str| EnumerateError::Malformed {
        what: SOURCE.to_owned(),
        detail: detail.to_owned(),
    };
    let drive = facts
        .system_drive
        .as_deref()
        .filter(|d| !d.is_empty())
        .ok_or_else(|| malformed("system drive unknown"))?;
    let host = Host {
        facts,
        drive,
        start: started_from(facts),
    };
    if !facts.volumes.iter().filter(|v| host.is_system(v)).any(|v| {
        v.extents
            .iter()
            .any(|e| facts.disks.iter().any(|d| d.number == e.disk))
    }) {
        return Err(malformed("no enumerated disk holds the system volume"));
    }
    let mut disks: Vec<Disk> = facts.disks.iter().map(|raw| host.disk(raw)).collect();
    tell_apart(&mut disks);
    Ok(disks)
}

fn started_from(facts: &WindowsFacts) -> Option<RawExtent> {
    let name = facts.system_partition.as_deref()?;
    let volume = facts.volumes.iter().find(|volume| {
        volume
            .device
            .as_deref()
            .is_some_and(|device| device.eq_ignore_ascii_case(name))
    })?;
    volume.extents.iter().copied().find(|extent| {
        facts.disks.iter().any(|disk| {
            disk.number == extent.disk && disk.partitions.iter().any(|p| p.offset == extent.offset)
        })
    })
}

struct Host<'a> {
    facts: &'a WindowsFacts,
    drive: &'a str,
    start: Option<RawExtent>,
}

impl Host<'_> {
    fn is_system(&self, volume: &RawVolume) -> bool {
        volume
            .mount_points
            .iter()
            .any(|m| is_on_drive(m, self.drive))
    }

    fn may_start_windows(&self, raw: &RawDisk, partition: &RawPartition) -> bool {
        match self.start {
            Some(start) => (start.disk, start.offset) == (raw.number, partition.offset),
            None => {
                let (bus, kind) = bus_of(raw.bus_type);
                is_esp(partition) && kind == DiskKind::Physical && !bus.is_removable()
            }
        }
    }

    fn disk(&self, raw: &RawDisk) -> Disk {
        let (bus, kind) = bus_of(raw.bus_type);
        let hosts_system = self
            .facts
            .volumes
            .iter()
            .any(|v| self.is_system(v) && v.extents.iter().any(|e| e.disk == raw.number));
        let path = format!(r"\\.\PhysicalDrive{}", raw.number);
        let partitions = raw
            .partitions
            .iter()
            .map(|partition| self.partition(raw, &path, partition, hosts_system))
            .collect();
        let model = [raw.vendor.as_deref(), raw.product.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        Disk {
            id: stable_id(raw, bus),
            path,
            model,
            serial: raw.serial.clone(),
            size_bytes: raw.size_bytes,
            bus,
            kind,
            removable_flag: raw.removable,
            logical_block_size: raw.block_size,
            location: raw
                .instance
                .as_deref()
                .filter(|instance| kind == DiskKind::Physical && follows_the_port(instance))
                .map(instance_id),
            fs_type: None,
            holders: self.holders(raw),
            partitions,
        }
    }

    fn holders(&self, raw: &RawDisk) -> Vec<String> {
        self.facts
            .volumes
            .iter()
            .filter(|v| {
                v.extents.iter().any(|e| e.disk == raw.number)
                    && (v.extents.len() > 1
                        || !v
                            .extents
                            .iter()
                            .any(|e| raw.partitions.iter().any(|p| p.offset == e.offset)))
            })
            .map(|v| v.name.clone())
            .collect()
    }

    fn partition(
        &self,
        raw: &RawDisk,
        path: &str,
        partition: &RawPartition,
        hosts_system: bool,
    ) -> Partition {
        let volume = self.facts.volumes.iter().find(|v| {
            matches!(v.extents.as_slice(), [e] if e.disk == raw.number && e.offset == partition.offset)
        });
        let starts_windows = self.may_start_windows(raw, partition);
        let file_system = volume
            .and_then(|v| v.file_system.as_deref())
            .map(file_system_name);
        Partition {
            path: format!(r"{path}\Partition{}", partition.number),
            label: volume.and_then(|v| v.label.clone()),
            fs_type: signature_of(partition).map(str::to_owned).or(file_system),
            size_bytes: partition.size_bytes,
            mount_points: volume.map(|v| v.mount_points.clone()).unwrap_or_default(),
            holders: Vec::new(),
            is_system_volume: volume.is_some_and(|v| self.is_system(v))
                || (starts_windows && !is_esp(partition)),
            is_active_esp: (hosts_system || starts_windows) && is_esp(partition),
        }
    }
}

#[must_use]
pub fn disk_number(path: &str) -> Option<u32> {
    let digits = path.strip_prefix(r"\\.\PhysicalDrive")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

#[must_use]
pub fn partition_numbers(path: &str) -> Option<(u32, u32)> {
    let (disk, part) = path.rsplit_once(r"\Partition")?;
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((disk_number(disk)?, part.parse().ok()?))
}

#[must_use]
pub fn disk_of(path: &str) -> Option<u32> {
    disk_number(path).or_else(|| partition_numbers(path).map(|(disk, _)| disk))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreshTable {
    No,
    Whole,
    Partition(u32),
}

#[must_use]
pub fn helper_refuses(reasons: &[Exclusion], fresh: FreshTable) -> bool {
    reasons.iter().any(|reason| match (reason, fresh) {
        (Exclusion::MountedOutsideUserPaths { .. }, FreshTable::Whole) => false,
        (Exclusion::MountedOutsideUserPaths { partition, .. }, FreshTable::Partition(number)) => {
            partition_numbers(partition).map(|(_, part)| part) != Some(number)
        }
        _ => true,
    })
}

pub(crate) fn from_capture(reads: &[SourceRead]) -> Option<Result<Vec<Disk>, EnumerateError>> {
    crate::enumerate::captured::<WindowsFacts>(reads, SOURCE)
        .map(|facts| facts.and_then(|facts| normalize(&facts)))
}

#[must_use]
pub fn sanitize(content: &str) -> String {
    let Ok(mut facts) = serde_json::from_str::<WindowsFacts>(content) else {
        return String::new();
    };
    for disk in &mut facts.disks {
        disk.serial = disk.serial.as_ref().map(|_| redact::SERIAL.to_owned());
        disk.instance = disk.instance.as_ref().map(|_| redact::HIDDEN.to_owned());
    }
    for volume in &mut facts.volumes {
        volume.label = volume.label.as_ref().map(|_| redact::HIDDEN.to_owned());
    }
    serde_json::to_string(&facts).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mounted(partition: &str) -> Exclusion {
        Exclusion::MountedOutsideUserPaths {
            partition: partition.to_owned(),
            mount: "D:".to_owned(),
        }
    }

    #[test]
    fn only_the_formatted_partition_can_be_mounted_by_the_system() {
        let disk = r"\\.\PhysicalDrive2";
        let first = [mounted(&format!(r"{disk}\Partition1"))];
        let second = [mounted(&format!(r"{disk}\Partition2"))];
        assert!(!helper_refuses(&first, FreshTable::Partition(1)));
        assert!(helper_refuses(&second, FreshTable::Partition(1)));
        assert!(!helper_refuses(&second, FreshTable::Whole));
        assert!(helper_refuses(&first, FreshTable::No));
    }

    #[test]
    fn another_exclusion_always_refuses() {
        let system = [Exclusion::SystemVolume {
            partition: r"\\.\PhysicalDrive2\Partition1".to_owned(),
        }];
        assert!(helper_refuses(&system, FreshTable::Whole));
        assert!(helper_refuses(&system, FreshTable::Partition(1)));
    }
    use crate::safety::{Eligibility, Exclusion, FilterOptions, evaluate};

    fn volume(name: &str, mount: &[&str], fs: &str, extents: &[(u32, u64)]) -> RawVolume {
        RawVolume {
            name: name.to_owned(),
            device: Some(device(name)),
            mount_points: mount.iter().map(|m| (*m).to_owned()).collect(),
            file_system: Some(fs.to_owned()),
            label: None,
            extents: extents
                .iter()
                .map(|&(disk, offset)| RawExtent { disk, offset })
                .collect(),
        }
    }

    fn device(volume: &str) -> String {
        format!(r"\Device\Volume-{volume}")
    }

    fn part(number: u32, offset: u64, gpt: Option<&str>) -> RawPartition {
        RawPartition {
            number,
            offset,
            size_bytes: 1 << 30,
            gpt_type: gpt.map(str::to_owned),
            mbr_type: None,
        }
    }

    fn workstation() -> WindowsFacts {
        WindowsFacts {
            system_drive: Some("C:".to_owned()),
            system_partition: Some(device("esp")),
            disks: vec![
                RawDisk {
                    number: 0,
                    bus_type: 11,
                    product: Some("SSD".to_owned()),
                    serial: Some("S0".to_owned()),
                    size_bytes: 500 << 30,
                    partitions: vec![part(1, 1 << 20, Some(GPT_ESP)), part(2, 1 << 30, None)],
                    ..RawDisk::default()
                },
                RawDisk {
                    number: 1,
                    bus_type: 7,
                    vendor: Some("General".to_owned()),
                    product: Some("UDisk".to_owned()),
                    serial: Some("U 1".to_owned()),
                    size_bytes: 32 << 30,
                    partitions: vec![part(1, 1 << 20, None)],
                    ..RawDisk::default()
                },
            ],
            volumes: vec![
                volume("esp", &[], "FAT32", &[(0, 1 << 20)]),
                volume("sys", &["c:\\"], "NTFS", &[(0, 1 << 30)]),
                volume("key", &["E:\\"], "FAT32", &[(1, 1 << 20)]),
            ],
        }
    }

    fn verdict(disk: &Disk) -> Eligibility {
        evaluate(disk, FilterOptions::default())
    }

    #[test]
    fn only_a_whole_disk_has_a_number() {
        assert_eq!(disk_number(r"\\.\PhysicalDrive12"), Some(12));
        for refuse in [
            r"\\.\PhysicalDrive",
            r"\\.\PhysicalDrive1\Partition1",
            r"\\.\C:",
            "C:\\image.img",
            "PhysicalDrive1",
        ] {
            assert_eq!(disk_number(refuse), None, "{refuse}");
        }
        assert_eq!(
            partition_numbers(r"\\.\PhysicalDrive2\Partition1"),
            Some((2, 1))
        );
        assert_eq!(partition_numbers(r"\\.\PhysicalDrive2"), None);
        assert_eq!(disk_of(r"\\.\PhysicalDrive2"), Some(2));
        assert_eq!(disk_of(r"\\.\PhysicalDrive2\Partition1"), Some(2));
        assert_eq!(disk_of(r"\\.\C:"), None);
        assert_eq!(partition_numbers(r"\\.\PhysicalDrive2\Partition1;x"), None);
    }

    #[test]
    fn system_disk_is_forbidden_and_the_key_offered() -> Result<(), EnumerateError> {
        let disks = normalize(&workstation())?;
        assert_eq!(disks[0].path, r"\\.\PhysicalDrive0");
        assert!(disks[0].partitions[1].is_system_volume);
        assert!(disks[0].partitions[0].is_active_esp);
        assert!(matches!(
            verdict(&disks[0]),
            Eligibility::Excluded { reasons }
                if reasons.iter().any(|r| matches!(r, Exclusion::SystemVolume { .. }))
        ));
        assert_eq!(disks[1].id, "usb-U_1");
        assert_eq!(disks[1].model, "General UDisk");
        assert_eq!(disks[1].partitions[0].fs_type.as_deref(), Some("vfat"));
        assert!(matches!(verdict(&disks[1]), Eligibility::Offered { .. }));
        Ok(())
    }

    const BOOT_PATH: &str = r"\\.\PhysicalDrive2";

    fn boot_disk(bus_type: i32, gpt_type: Option<&str>, mbr_type: Option<u8>) -> RawDisk {
        RawDisk {
            number: 2,
            bus_type,
            serial: Some("S2".to_owned()),
            size_bytes: 250 << 30,
            partitions: vec![RawPartition {
                mbr_type,
                ..part(1, 1 << 20, gpt_type)
            }],
            ..RawDisk::default()
        }
    }

    fn started_from(disk: RawDisk) -> WindowsFacts {
        let mut facts = workstation();
        facts.volumes[0] = volume("esp", &[], "FAT32", &[(disk.number, 1 << 20)]);
        facts.disks[0].partitions.remove(0);
        facts.disks.push(disk);
        facts
    }

    fn with_internal(disk: &Disk) -> Eligibility {
        let options = FilterOptions {
            show_internal: true,
            allow_virtual: true,
        };
        evaluate(disk, options)
    }

    #[test]
    fn the_disk_windows_starts_from_is_forbidden_away_from_the_system_drive()
    -> Result<(), EnumerateError> {
        for (bus_type, gpt_type, mbr_type) in [
            (17, Some(GPT_ESP), None),
            (11, None, Some(MBR_ESP)),
            (7, Some(GPT_ESP), None),
            (11, None, Some(0x07)),
        ] {
            let disks = normalize(&started_from(boot_disk(bus_type, gpt_type, mbr_type)))?;
            assert_eq!(disks[2].path, BOOT_PATH);
            assert!(
                matches!(
                    with_internal(&disks[2]),
                    Eligibility::Excluded { reasons } if reasons.iter().any(|reason| matches!(
                        reason,
                        Exclusion::ActiveEsp { partition } | Exclusion::SystemVolume { partition }
                            if *partition == format!(r"{BOOT_PATH}\Partition1")
                    ))
                ),
                "bus {bus_type}, {gpt_type:?} {mbr_type:?}"
            );
            assert!(matches!(verdict(&disks[1]), Eligibility::Offered { .. }));
        }
        Ok(())
    }

    #[test]
    fn a_second_internal_disk_with_an_efi_partition_is_writable_when_windows_starts_elsewhere()
    -> Result<(), EnumerateError> {
        let mut facts = workstation();
        facts.disks.push(boot_disk(17, Some(GPT_ESP), None));
        assert!(with_internal(&normalize(&facts)?[2]).is_internal());
        Ok(())
    }

    #[test]
    fn an_unknown_start_partition_forbids_internal_disks_with_an_efi_partition()
    -> Result<(), EnumerateError> {
        let mut unread = started_from(boot_disk(17, Some(GPT_ESP), None));
        unread.system_partition = None;
        let mut unmatched = unread.clone();
        unmatched.system_partition = Some(device("absent"));
        let mut elsewhere = unread.clone();
        elsewhere.system_partition = Some(device("esp"));
        elsewhere.volumes[0].extents = vec![RawExtent { disk: 9, offset: 0 }];
        let mut unplaced = elsewhere.clone();
        unplaced.volumes[0].extents = vec![RawExtent { disk: 0, offset: 7 }];
        for mut facts in [unread, unmatched, elsewhere, unplaced] {
            facts.disks[1].partitions[0].gpt_type = Some(GPT_ESP.to_owned());
            let disks = normalize(&facts)?;
            assert!(matches!(
                with_internal(&disks[2]),
                Eligibility::Excluded { reasons }
                    if reasons.iter().any(|r| matches!(r, Exclusion::ActiveEsp { .. }))
            ));
            assert!(
                matches!(verdict(&disks[1]), Eligibility::Offered { .. }),
                "a key keeps its EFI partition"
            );
            facts.disks[2].bus_type = 15;
            assert!(
                !normalize(&facts)?[2].partitions[0].is_active_esp,
                "a virtual disk does not start this host"
            );
            facts.disks[2].bus_type = 17;
            facts.disks[2].partitions[0].gpt_type = None;
            assert!(with_internal(&normalize(&facts)?[2]).is_internal());
        }
        Ok(())
    }

    #[test]
    fn usb_hard_disk_reported_fixed_stays_usb() -> Result<(), EnumerateError> {
        let mut facts = workstation();
        facts.disks[1].removable = false;
        assert!(matches!(
            verdict(&normalize(&facts)?[1]),
            Eligibility::Offered { .. }
        ));
        Ok(())
    }

    #[test]
    fn without_a_found_system_volume_the_enumeration_fails() {
        let mut unknown = workstation();
        unknown.system_drive = None;
        assert!(normalize(&unknown).is_err());
        let mut absent = workstation();
        absent.system_drive = Some("Z:".to_owned());
        assert!(normalize(&absent).is_err());
        let mut subfolder = workstation();
        subfolder.volumes[1].mount_points = vec!["C:\\mnt\\x\\".to_owned()];
        assert!(normalize(&subfolder).is_err());
    }

    #[test]
    fn spanned_volume_forbids_all_its_disks() -> Result<(), EnumerateError> {
        let mut facts = workstation();
        facts
            .volumes
            .push(volume("span", &["F:\\"], "NTFS", &[(1, 1 << 20), (0, 9)]));
        let disks = normalize(&facts)?;
        assert_eq!(disks[1].holders, ["span"]);
        assert!(matches!(verdict(&disks[1]), Eligibility::Excluded { .. }));
        Ok(())
    }

    #[test]
    fn dynamic_disks_and_storage_spaces_are_forbidden() -> Result<(), EnumerateError> {
        for gpt in [GPT_LDM[0], GPT_LDM[1], GPT_SPACES] {
            let mut facts = workstation();
            facts.disks[1].partitions[0].gpt_type = Some(gpt.to_owned());
            assert!(
                matches!(
                    verdict(&normalize(&facts)?[1]),
                    Eligibility::Excluded { .. }
                ),
                "{gpt}"
            );
        }
        let mut facts = workstation();
        facts.disks[1].partitions[0].mbr_type = Some(MBR_LDM);
        assert!(matches!(
            verdict(&normalize(&facts)?[1]),
            Eligibility::Excluded { .. }
        ));
        Ok(())
    }

    #[test]
    fn vhd_is_virtual_and_unknown_bus_stays_internal() -> Result<(), EnumerateError> {
        let mut facts = workstation();
        facts.disks[1].bus_type = 15;
        let disks = normalize(&facts)?;
        assert_eq!(
            (disks[1].bus, disks[1].kind),
            (Bus::Virtual, DiskKind::HostVirtual)
        );
        facts.disks[1].bus_type = 99;
        assert_eq!(normalize(&facts)?[1].bus, Bus::Unknown);
        Ok(())
    }

    #[test]
    fn ids_without_serial_and_duplicates() -> Result<(), EnumerateError> {
        let mut facts = workstation();
        facts.disks[1].serial = None;
        facts.disks[1].instance =
            Some(r"\\?\SCSI#Disk&Ven_Msft&Prod_VD#2&1f&0&000#{53f56307-b6bf}".to_owned());
        assert_eq!(
            normalize(&facts)?[1].id,
            "disk-scsi-disk-ven_msft-prod_vd-2-1f-0-000"
        );
        facts.disks[1].instance = None;
        assert_eq!(normalize(&facts)?[1].id, "physicaldrive1");
        let mut clone = facts.disks[1].clone();
        facts.disks[1].serial = Some("X".to_owned());
        clone.serial = Some("X".to_owned());
        clone.number = 2;
        facts.disks.push(clone);
        let disks = normalize(&facts)?;
        assert_eq!(
            (disks[1].id.as_str(), disks[2].id.as_str()),
            ("usb-X-1", "usb-X-2")
        );
        Ok(())
    }

    #[test]
    fn only_an_instance_made_by_windows_is_a_port() -> Result<(), EnumerateError> {
        let key = |number: u32, serial: Option<&str>, instance: &str| RawDisk {
            number,
            bus_type: 7,
            serial: serial.map(str::to_owned),
            size_bytes: 32 << 30,
            instance: Some(format!(
                r"\\?\USBSTOR#Disk&Ven_General&Prod_UDisk&Rev_5.00#{instance}#{{53f56307-b6bf}}"
            )),
            ..RawDisk::default()
        };
        let with = |keys: [RawDisk; 2]| {
            let mut facts = workstation();
            facts.disks.truncate(1);
            facts.disks.extend(keys);
            normalize(&facts)
        };
        let disks = with([
            key(1, Some("S1"), "S1&0"),
            key(2, Some("S1"), "7&2e0b4c3c&0&S1&0"),
        ])?;
        assert_eq!(disks[1].location, None);
        assert_eq!(disks[1].id, "usb-S1-1");

        for serial in [Some("S1"), None] {
            let disks = with([
                key(1, serial, "7&2e0b4c3c&0&_&0"),
                key(2, serial, "7&1a5c9d10&0&_&0"),
            ])?;
            assert_eq!(
                disks[1].location.as_deref(),
                Some("usbstor-disk-ven_general-prod_udisk-rev_5-00-7-2e0b4c3c-0-_-0")
            );
            assert!(disks[1].id.contains("2e0b4c3c"), "{}", disks[1].id);
            assert!(disks[2].id.contains("1a5c9d10"), "{}", disks[2].id);
        }

        let mut virtual_disk = key(1, None, "2&1f4adffe&0&000001");
        virtual_disk.bus_type = 15;
        let disks = with([virtual_disk, key(2, Some("S2"), "S2&0")])?;
        assert_eq!(disks[1].location, None);
        Ok(())
    }

    #[test]
    fn capture_replays_and_masks_what_identifies() -> Result<(), Box<dyn std::error::Error>> {
        let mut facts = workstation();
        facts.volumes[2].label = Some("PERSONAL".to_owned());
        let sanitized = sanitize(&serde_json::to_string(&facts)?);
        assert!(
            !sanitized.contains("S0") && !sanitized.contains("PERSONAL"),
            "{sanitized}"
        );
        assert!(sanitized.contains(redact::SERIAL), "{sanitized}");
        assert_eq!(sanitize("unreadable"), "");
        let read = SourceRead {
            path: SOURCE.to_owned(),
            kind: "file".to_owned(),
            ok: true,
            bytes: None,
            error: None,
            micros: 0,
            content: Some(sanitized),
        };
        let disks = from_capture(std::slice::from_ref(&read)).ok_or("capture")??;
        assert_eq!(disks.len(), 2);
        assert!(from_capture(&[]).is_none());

        let started = started_from(boot_disk(17, Some(GPT_ESP), None));
        let masked = SourceRead {
            content: Some(sanitize(&serde_json::to_string(&started)?)),
            ..read.clone()
        };
        let disks = from_capture(&[masked]).ok_or("capture")??;
        assert!(disks[2].partitions[0].is_active_esp);
        let older = serde_json::to_string(&started)?
            .replace("system_partition", "unread")
            .replace("\"device\"", "\"ignored\"");
        let read = SourceRead {
            content: Some(older),
            ..read
        };
        let disks = from_capture(&[read]).ok_or("capture")??;
        assert!(disks[2].partitions[0].is_active_esp);
        Ok(())
    }
}
