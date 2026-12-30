// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::disk::{Bus, Disk, DiskKind, Partition};
use crate::enumerate::{EnumerateError, SourceRead};
use crate::redact;
use crate::twins::tell_apart;

pub const SOURCE: &str = "macos:facts";

/// What `diskutil info` says of a disk, partition or volume, uninterpreted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawMedia {
    /// `disk0`, `disk0s2`.
    pub device: String,
    pub whole: bool,
    /// Whole disk it belongs to.
    pub parent: String,
    pub bus: Option<String>,
    pub internal: bool,
    pub removable: bool,
    pub name: Option<String>,
    /// From `ioreg`: `diskutil` does not give it.
    #[serde(default)]
    pub serial: Option<String>,
    pub size_bytes: u64,
    /// `DeviceBlockSize`: bytes per logical sector.
    #[serde(default)]
    pub block_size: Option<u32>,
    /// USB `locationID` from `ioreg`.
    #[serde(default)]
    pub location: Option<String>,
    /// `EFI`, `Apple_APFS`, `Microsoft Basic Data`...
    pub content: Option<String>,
    pub file_system: Option<String>,
    pub label: Option<String>,
    pub mount: Option<String>,
    /// For an APFS volume or disk: the physical partitions behind it.
    pub physical_stores: Vec<String>,
}

pub fn media_from_info(info: &Value) -> Result<RawMedia, EnumerateError> {
    let text = |key: &str| {
        info[key]
            .as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    let device = text("DeviceIdentifier").ok_or_else(|| EnumerateError::Malformed {
        what: "diskutil info".to_owned(),
        detail: "no DeviceIdentifier".to_owned(),
    })?;
    let flag = |key: &str| info[key].as_bool().unwrap_or(false);
    Ok(RawMedia {
        whole: flag("WholeDisk"),
        parent: text("ParentWholeDisk").unwrap_or_else(|| device.clone()),
        bus: text("BusProtocol"),
        internal: flag("Internal"),
        removable: flag("RemovableMediaOrExternalDevice") || flag("Removable"),
        name: text("MediaName").or_else(|| text("IORegistryEntryName")),
        serial: None,
        size_bytes: info["TotalSize"]
            .as_u64()
            .or_else(|| info["Size"].as_u64())
            .unwrap_or(0),
        block_size: info["DeviceBlockSize"]
            .as_u64()
            .and_then(|size| u32::try_from(size).ok()),
        location: None,
        content: text("Content"),
        file_system: text("FilesystemType"),
        label: text("VolumeName"),
        mount: text("MountPoint"),
        physical_stores: info["APFSPhysicalStores"]
            .as_array()
            .map(|stores| {
                stores
                    .iter()
                    .filter_map(|s| s["APFSPhysicalStore"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        device,
    })
}

fn bus_of(media: &RawMedia) -> (Bus, DiskKind) {
    let bus = match media.bus.as_deref() {
        Some("USB") => Bus::Usb,
        Some("Secure Digital") => Bus::Sd,
        Some("SATA" | "ATA") => Bus::Sata,
        Some("PCI-Express" | "NVMe" | "Apple Fabric") => Bus::Nvme,
        Some("SAS" | "SCSI" | "Fibre Channel Interface") => Bus::Scsi,
        Some("Disk Image" | "Virtual Interface") => return (Bus::Virtual, DiskKind::HostVirtual),
        _ => Bus::Unknown,
    };
    (bus, DiskKind::Physical)
}

fn is_system_mount(mount: &str) -> bool {
    mount == "/" || mount.starts_with("/System/Volumes/")
}

fn stable_id(whole: &RawMedia, bus: Bus) -> String {
    let name = whole.name.as_deref().unwrap_or("disk");
    let bus = crate::describe::bus_label(bus, crate::lang::Lang::En);
    let id = match &whole.serial {
        Some(serial) => format!("{bus}-{serial}"),
        None => format!("{bus}-{name}-{}", whole.size_bytes),
    };
    id.split_whitespace().collect::<Vec<_>>().join("_")
}

fn synthesized(m: &RawMedia) -> bool {
    !m.physical_stores.is_empty()
}

pub fn normalize(media: &[RawMedia]) -> Result<Vec<Disk>, EnumerateError> {
    let mut disks: Vec<Disk> = media
        .iter()
        .filter(|m| m.whole && !synthesized(m))
        .map(|whole| disk_of(media, whole))
        .collect();
    if !disks
        .iter()
        .any(|d| d.partitions.iter().any(|p| p.is_system_volume))
    {
        return Err(EnumerateError::Malformed {
            what: SOURCE.to_owned(),
            detail: "no physical disk holds the system volume".to_owned(),
        });
    }
    mark_active_esp(media, &mut disks);
    tell_apart(&mut disks);
    Ok(disks)
}

fn disk_of(media: &[RawMedia], whole: &RawMedia) -> Disk {
    let (bus, kind) = bus_of(whole);
    let mut partitions: Vec<Partition> = media
        .iter()
        .filter(|m| !m.whole && m.parent == whole.device && !synthesized(m))
        .map(|part| partition_of(media, part))
        .collect();
    partitions
        .extend(Some(partition_of(media, whole)).filter(|volume| !volume.mount_points.is_empty()));
    Disk {
        id: stable_id(whole, bus),
        path: format!("/dev/{}", whole.device),
        model: whole.name.clone().unwrap_or_default(),
        serial: whole.serial.clone(),
        size_bytes: whole.size_bytes,
        bus,
        kind,
        removable_flag: whole.removable,
        logical_block_size: whole.block_size,
        location: whole.location.clone(),
        fs_type: None,
        holders: Vec::new(),
        partitions,
    }
}

fn partition_of(media: &[RawMedia], part: &RawMedia) -> Partition {
    let mut mount_points: Vec<String> = part.mount.iter().cloned().collect();
    mount_points.extend(
        media
            .iter()
            .filter(|v| v.physical_stores.contains(&part.device))
            .filter_map(|v| v.mount.clone()),
    );
    Partition {
        path: format!("/dev/{}", part.device),
        label: part.label.clone(),
        fs_type: part.file_system.clone(),
        size_bytes: part.size_bytes,
        is_system_volume: mount_points.iter().any(|m| is_system_mount(m)),
        mount_points,
        holders: Vec::new(),
        is_active_esp: false,
    }
}

fn mark_active_esp(media: &[RawMedia], disks: &mut [Disk]) {
    let esps: Vec<String> = media
        .iter()
        .filter(|m| m.content.as_deref() == Some("EFI"))
        .map(|m| format!("/dev/{}", m.device))
        .collect();
    for disk in disks {
        if disk.partitions.iter().any(|p| p.is_system_volume) {
            for part in &mut disk.partitions {
                part.is_active_esp = esps.contains(&part.path);
            }
        }
    }
}

#[must_use]
pub fn serials_from_ioreg(text: &str) -> Vec<(String, String)> {
    fn value_after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
        let rest = line.split_once(key)?.1.trim_start().strip_prefix('=')?;
        let rest = rest.trim_start().strip_prefix('"')?;
        Some(rest.split_once('"')?.0.trim())
    }
    let mut found = Vec::new();
    let mut serial: Option<String> = None;
    for line in text.lines() {
        if line.starts_with("+-o ") {
            serial = None;
        }
        let read = [
            "\"USB Serial Number\"",
            "\"kUSBSerialNumberString\"",
            "\"Serial Number\"",
        ]
        .iter()
        .find_map(|key| value_after(line, key));
        if serial.is_none()
            && let Some(value) = read.filter(|v| !v.is_empty())
        {
            serial = Some(value.to_owned());
        }
        if let (Some(serial), Some(device)) = (&serial, value_after(line, "\"BSD Name\""))
            && raw_disk_path(&format!("/dev/{device}")).is_some()
        {
            found.push((device.to_owned(), serial.clone()));
        }
    }
    found
}

#[must_use]
pub fn locations_from_ioreg(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut location: Option<String> = None;
    for line in text.lines() {
        if line.starts_with("+-o ") {
            location = None;
        }
        if let Some((_, value)) = line.split_once("\"locationID\"") {
            let value = value.trim_start().trim_start_matches('=').trim();
            if !value.is_empty() {
                location = Some(value.to_owned());
            }
        }
        if let (Some(location), Some((_, rest))) = (&location, line.split_once("\"BSD Name\""))
            && let Some(device) = rest.split('"').nth(1)
            && raw_disk_path(&format!("/dev/{device}")).is_some()
        {
            found.push((device.to_owned(), location.clone()));
        }
    }
    found
}

#[must_use]
pub fn raw_disk_path(path: &str) -> Option<String> {
    let digits = path.strip_prefix("/dev/disk")?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("/dev/rdisk{digits}"))
}

pub(crate) fn from_capture(reads: &[SourceRead]) -> Option<Result<Vec<Disk>, EnumerateError>> {
    crate::enumerate::captured::<Vec<RawMedia>>(reads, SOURCE)
        .map(|media| media.and_then(|media| normalize(&media)))
}

#[must_use]
pub fn sanitize(content: &str) -> String {
    let Ok(mut media) = serde_json::from_str::<Vec<RawMedia>>(content) else {
        return String::new();
    };
    for item in &mut media {
        item.label = item.label.as_ref().map(|_| redact::HIDDEN.to_owned());
        item.serial = item.serial.as_ref().map(|_| redact::SERIAL.to_owned());
        if let Some(mount) = &item.mount
            && mount.starts_with("/Volumes/")
        {
            item.mount = Some(format!("/Volumes/{}", redact::HIDDEN));
        }
    }
    serde_json::to_string(&media).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Access;
    use crate::safety::{Eligibility, Exclusion, FilterOptions, evaluate};
    use crate::target::{TargetIdentity, reverify};

    fn whole(device: &str, bus: &str) -> RawMedia {
        RawMedia {
            device: device.to_owned(),
            whole: true,
            parent: device.to_owned(),
            bus: Some(bus.to_owned()),
            name: Some("Media".to_owned()),
            size_bytes: 1 << 40,
            ..RawMedia::default()
        }
    }

    fn part(device: &str, parent: &str, content: &str) -> RawMedia {
        RawMedia {
            device: device.to_owned(),
            parent: parent.to_owned(),
            content: Some(content.to_owned()),
            size_bytes: 1 << 30,
            ..RawMedia::default()
        }
    }

    fn mac() -> Vec<RawMedia> {
        let mut container = whole("disk3", "PCI-Express");
        container.physical_stores = vec!["disk0s2".to_owned()];
        let mut system_volume = part("disk3s1", "disk3", "41504653");
        system_volume.mount = Some("/".to_owned());
        system_volume.physical_stores = vec!["disk0s2".to_owned()];
        let mut usb_key = part("disk2s1", "disk2", "Microsoft Basic Data");
        usb_key.mount = Some("/Volumes/KEY".to_owned());
        usb_key.file_system = Some("msdos".to_owned());
        vec![
            whole("disk0", "PCI-Express"),
            part("disk0s1", "disk0", "EFI"),
            part("disk0s2", "disk0", "Apple_APFS"),
            container,
            system_volume,
            whole("disk2", "USB"),
            usb_key,
        ]
    }

    #[test]
    fn disk_carrying_apfs_is_forbidden_and_the_key_offered() -> Result<(), EnumerateError> {
        let disks = normalize(&mac())?;
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].path, "/dev/disk0");
        assert!(disks[0].partitions[1].is_system_volume);
        assert!(disks[0].partitions[0].is_active_esp);
        assert!(matches!(
            evaluate(&disks[0], FilterOptions::default()),
            Eligibility::Excluded { reasons }
                if reasons.iter().any(|r| matches!(r, Exclusion::SystemVolume { .. }))
        ));
        assert!(matches!(
            evaluate(&disks[1], FilterOptions::default()),
            Eligibility::Offered { .. }
        ));
        Ok(())
    }

    #[test]
    fn a_file_system_on_the_whole_disk_shows_its_mount() -> Result<(), EnumerateError> {
        for (mount, offered) in [("/Volumes/KEY", true), ("/private/var/data", false)] {
            let mut media = mac();
            media[5].mount = Some(mount.to_owned());
            media[5].file_system = Some("msdos".to_owned());
            media.truncate(6);
            let disks = normalize(&media)?;
            assert_eq!(crate::target::mount_points(&disks[1]), [mount]);
            assert_eq!(disks[1].partitions[0].path, "/dev/disk2");
            let verdict = evaluate(&disks[1], FilterOptions::default());
            assert_eq!(verdict.is_writable(), offered, "{mount}");
        }
        Ok(())
    }

    #[test]
    fn without_a_found_system_the_enumeration_fails() {
        let without_media: Vec<RawMedia> = mac()
            .into_iter()
            .filter(|m| m.device != "disk3s1")
            .collect();
        assert!(normalize(&without_media).is_err());
        let mut elsewhere = mac();
        elsewhere[4].mount = Some("/Volumes/x".to_owned());
        assert!(normalize(&elsewhere).is_err());
    }

    #[test]
    fn image_is_virtual_and_unknown_bus_stays_internal() -> Result<(), EnumerateError> {
        let mut media = mac();
        media[5].bus = Some("Disk Image".to_owned());
        assert_eq!(normalize(&media)?[1].bus, Bus::Virtual);
        media[5].bus = Some("Thunderbolt".to_owned());
        assert_eq!(normalize(&media)?[1].bus, Bus::Unknown);
        Ok(())
    }

    #[test]
    fn only_a_whole_disk_has_a_raw_path() {
        assert_eq!(raw_disk_path("/dev/disk2").as_deref(), Some("/dev/rdisk2"));
        for refuse in ["/dev/disk2s1", "/dev/disk", "/dev/rdisk2", "/tmp/disk2"] {
            assert_eq!(raw_disk_path(refuse), None, "{refuse}");
        }
    }

    #[test]
    fn serial_read_from_ioreg_and_used_as_id() -> Result<(), EnumerateError> {
        let usb = r#"
+-o UDisk@01100000  <class IOUSBHostDevice>
  | {
  |   "USB Serial Number" = "ABC 123"
  | }
  +-o IOMedia  <class IOMedia>
      {
        "BSD Name" = "disk2"
      }
      +-o partition
          {
            "BSD Name" = "disk2s1"
          }
+-o Sans  <class IOUSBHostDevice>
  +-o IOMedia  <class IOMedia>
        "BSD Name" = "disk3"
"#;
        assert_eq!(
            serials_from_ioreg(usb),
            [("disk2".to_owned(), "ABC 123".to_owned())]
        );
        let located = usb.replace(
            "\"USB Serial Number\" = \"ABC 123\"",
            "\"USB Serial Number\" = \"ABC 123\"\n  |   \"locationID\" = 17825792",
        );
        assert_eq!(
            locations_from_ioreg(&located),
            [("disk2".to_owned(), "17825792".to_owned())]
        );
        let internal = r#"+-o NVMe  <class IOBlockStorageDevice>
    "Device Characteristics" = {"Product Name"="X","Serial Number"="S0"}
    "BSD Name" = "disk0""#;
        assert_eq!(
            serials_from_ioreg(internal),
            [("disk0".to_owned(), "S0".to_owned())]
        );

        let mut media = mac();
        media[5].serial = Some("ABC 123".to_owned());
        assert_eq!(normalize(&media)?[1].id, "usb-ABC_123");
        Ok(())
    }

    #[test]
    fn reading_diskutil_info() -> Result<(), EnumerateError> {
        let info = serde_json::json!({
            "DeviceIdentifier": "disk3s1",
            "ParentWholeDisk": "disk3",
            "WholeDisk": false,
            "BusProtocol": "Apple Fabric",
            "Internal": true,
            "TotalSize": 1024,
            "FilesystemType": "apfs",
            "VolumeName": " Macintosh HD ",
            "MountPoint": "",
            "APFSPhysicalStores": [{"APFSPhysicalStore": "disk0s2"}]
        });
        let media = media_from_info(&info)?;
        assert_eq!(media.parent, "disk3");
        assert_eq!(media.label.as_deref(), Some("Macintosh HD"));
        assert_eq!(media.mount, None);
        assert_eq!(media.size_bytes, 1024);
        assert_eq!(media.physical_stores, ["disk0s2"]);
        assert!(media_from_info(&serde_json::json!({})).is_err());
        Ok(())
    }

    #[test]
    fn twins_carry_their_usb_port_and_two_cards_of_one_reader_are_not_written()
    -> Result<(), EnumerateError> {
        let twin = |device: &str, location: &str| RawMedia {
            serial: Some("S1".to_owned()),
            location: Some(location.to_owned()),
            ..whole(device, "USB")
        };
        let written = |disks: &[Disk]| {
            disks[1..].iter().all(|disk| {
                reverify(
                    &TargetIdentity::from(disk),
                    disks,
                    FilterOptions::default(),
                    Access::ReadWrite,
                )
                .is_ok()
            })
        };
        let mut media = mac()[..5].to_vec();
        media.extend([twin("disk5", "17825792"), twin("disk6", "18874368")]);
        let disks = normalize(&media)?;
        assert_eq!(disks[1].id, "usb-S1-17825792");
        assert_eq!(disks[2].id, "usb-S1-18874368");
        assert!(written(&disks));

        media.truncate(5);
        media.extend([twin("disk5", "17825792"), twin("disk6", "17825792")]);
        let disks = normalize(&media)?;
        assert_eq!(disks[1].id, "usb-S1-17825792-disk5");
        assert!(!written(&disks));
        Ok(())
    }

    #[test]
    fn duplicates_told_apart_and_capture_masked() -> Result<(), Box<dyn std::error::Error>> {
        let mut media = mac();
        media.push(whole("disk5", "USB"));
        let disks = normalize(&media)?;
        assert_eq!(disks[1].id, "usb-Media-1099511627776-disk2");
        assert_eq!(disks[2].id, "usb-Media-1099511627776-disk5");

        let mut serialized = mac();
        serialized[0].serial = Some("SN0042".to_owned());
        let sanitized = sanitize(&serde_json::to_string(&serialized)?);
        assert!(!sanitized.contains("SN0042"), "{sanitized}");
        assert!(!sanitized.contains("/Volumes/KEY"), "{sanitized}");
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
        assert_eq!(
            from_capture(std::slice::from_ref(&read))
                .ok_or("capture")??
                .len(),
            2
        );
        Ok(())
    }
}
