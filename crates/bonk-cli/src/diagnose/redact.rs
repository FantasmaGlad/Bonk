// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::redact::{HIDDEN, SERIAL, USER};
use bonk_hal::{Disk, SourceRead};
use serde_json::Value;

const DISTINCTIVE: usize = 4;
const NAMED_BY_HARDWARE: [&str; 4] = ["wwn-", "nvme-eui.", "nvme-uuid.", "nvme-nvme."];
const NAMED_BY_WINDOWS: &str = "disk-";
const NAMED_BY_SCSI: &str = "scsi-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Hidden(String);

impl Hidden {
    fn spellings(serial: &str) -> Vec<Self> {
        let serial = serial.trim().to_ascii_lowercase();
        let joined = serial.split_whitespace().collect::<Vec<_>>().join("_");
        let mut spelled = vec![bonk_hal::windows_facts::lowered(&serial), joined, serial];
        spelled.sort();
        spelled.dedup();
        spelled
            .into_iter()
            .filter(|text| !text.is_empty())
            .map(Self)
            .collect()
    }

    fn is_distinctive(&self) -> bool {
        self.0.chars().count() >= DISTINCTIVE
    }

    fn is_at(&self, text: &str, at: usize) -> bool {
        let joins = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        self.is_distinctive()
            || !(joins(text[..at].chars().next_back())
                || joins(text[at + self.0.len()..].chars().next()))
    }
}

fn mask(text: &str, hidden: &[Hidden]) -> String {
    let mut masked = text.to_owned();
    for word in hidden {
        let lower = masked.to_ascii_lowercase();
        let mut kept = String::with_capacity(masked.len());
        let mut from = 0;
        for (at, found) in lower.match_indices(&word.0) {
            if word.is_at(&lower, at) {
                kept.push_str(&masked[from..at]);
                kept.push_str(SERIAL);
                from = at + found.len();
            }
        }
        kept.push_str(&masked[from..]);
        masked = kept;
    }
    masked
}

fn mask_id(id: &str, serial: Option<&str>, location: Option<&str>) -> String {
    if let Some(prefix) = NAMED_BY_HARDWARE
        .iter()
        .find(|known| id.starts_with(**known))
    {
        return format!("{prefix}{SERIAL}");
    }
    let hidden = longest_first(serial.into_iter().flat_map(Hidden::spellings));
    let masked = mask(id, &hidden);
    if masked == id && id.starts_with(NAMED_BY_SCSI) {
        return format!("{NAMED_BY_SCSI}{SERIAL}");
    }
    if serial.is_none() && location.is_none() && id.starts_with(NAMED_BY_WINDOWS) {
        return format!("{NAMED_BY_WINDOWS}{SERIAL}");
    }
    masked
}

pub(super) fn masked(disk: &Disk) -> Disk {
    let hidden = longest_first(disk.serial.iter().flat_map(|s| Hidden::spellings(s)));
    Disk {
        id: mask_id(&disk.id, disk.serial.as_deref(), disk.location.as_deref()),
        serial: disk.serial.as_ref().map(|_| SERIAL.to_owned()),
        location: disk.location.as_deref().map(|port| mask(port, &hidden)),
        ..disk.clone()
    }
}

fn longest_first(hidden: impl IntoIterator<Item = Hidden>) -> Vec<Hidden> {
    let mut hidden: Vec<Hidden> = hidden.into_iter().collect();
    hidden.sort_by_key(|word| std::cmp::Reverse(word.0.len()));
    hidden
}

pub(super) fn serials(disks: &[Disk], reads: Option<&[SourceRead]>) -> Vec<Hidden> {
    longest_first(
        disks
            .iter()
            .filter_map(|disk| disk.serial.as_deref())
            .chain(reads.unwrap_or_default().iter().flat_map(serials_read))
            .flat_map(Hidden::spellings)
            .filter(Hidden::is_distinctive),
    )
}

const UDEV_SENSITIVE_KEYS: [&str; 9] = [
    "ID_WWN",
    "ID_WWN_WITH_EXTENSION",
    "ID_FS_UUID",
    "ID_FS_UUID_ENC",
    "ID_FS_UUID_SUB",
    "ID_PART_ENTRY_UUID",
    "ID_PART_TABLE_UUID",
    "ID_FS_LABEL",
    "ID_FS_LABEL_ENC",
];

fn udev_property(line: &str) -> Option<(&str, &str)> {
    line.strip_prefix("E:")?.split_once('=')
}

fn udev_serials(text: &str) -> Vec<&str> {
    let known: Vec<&str> = text
        .lines()
        .filter_map(udev_property)
        .filter(|(key, _)| key.contains("SERIAL"))
        .map(|(_, value)| value)
        .collect();
    let holds_another = |value: &str| {
        let shorter = known.iter().filter(|other| other.len() < value.len());
        let shorter = longest_first(shorter.flat_map(|other| Hidden::spellings(other)));
        mask(value, &shorter) != value
    };
    let alone = |value: &&str| !holds_another(value);
    known.iter().copied().filter(alone).collect()
}

fn sanitize_udev(text: &str) -> String {
    let hidden = longest_first(udev_serials(text).into_iter().flat_map(Hidden::spellings));
    text.lines()
        .map(|line| {
            if let Some((key, _)) = udev_property(line) {
                return if key.contains("SERIAL") {
                    format!("E:{key}={SERIAL}")
                } else if UDEV_SENSITIVE_KEYS.contains(&key) {
                    format!("E:{key}={HIDDEN}")
                } else {
                    line.to_owned()
                };
            }
            if let Some(link) = line.strip_prefix("S:")
                && [
                    "/by-uuid/",
                    "/by-partuuid/",
                    "/by-label/",
                    "/by-id/wwn-",
                    "eui.",
                ]
                .iter()
                .any(|marker| link.contains(marker))
            {
                let (dir, _) = link.rsplit_once('/').unwrap_or(("", link));
                return format!("S:{dir}/{HIDDEN}");
            }
            mask(line, &hidden)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn serials_read(read: &SourceRead) -> Vec<&str> {
    let content = read.content.as_deref().unwrap_or_default();
    if read.path.ends_with("/serial") {
        return vec![content.trim()];
    }
    if !read.path.contains(bonk_hal::UDEV_DATA) {
        return Vec::new();
    }
    udev_serials(content)
}

pub(super) fn sanitize_reads(reads: &[SourceRead]) -> Vec<SourceRead> {
    reads
        .iter()
        .cloned()
        .map(|mut read| {
            if read.path == bonk_hal::windows_facts::SOURCE {
                read.content = read
                    .content
                    .as_deref()
                    .map(bonk_hal::windows_facts::sanitize);
            }
            if read.path == bonk_hal::macos_facts::SOURCE {
                read.content = read.content.as_deref().map(bonk_hal::macos_facts::sanitize);
            }
            if read.path == bonk_hal::freebsd_facts::SOURCE {
                read.content = read
                    .content
                    .as_deref()
                    .map(bonk_hal::freebsd_facts::sanitize);
            }
            if read.kind == "file" && read.path.contains(bonk_hal::UDEV_DATA) {
                read.content = read.content.as_deref().map(sanitize_udev);
            }
            if read.kind == "file" && read.path.ends_with("/serial") && read.content.is_some() {
                read.content = Some(SERIAL.to_owned());
            }
            read
        })
        .collect()
}

pub(super) fn redact(value: &mut Value, serials: &[Hidden], user: Option<&str>) {
    match value {
        Value::String(text) => {
            *text = mask(text, serials);
            if let Some(user) = user.filter(|u| u.chars().count() >= 3)
                && text.contains('/')
                && text.split('/').any(|part| part == user)
            {
                *text = text
                    .split('/')
                    .map(|part| if part == user { USER } else { part })
                    .collect::<Vec<_>>()
                    .join("/");
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| redact(v, serials, user)),
        Value::Object(map) => map.values_mut().for_each(|v| redact(v, serials, user)),
        _ => {}
    }
}
