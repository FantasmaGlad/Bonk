use bonk_hal::redact::{HIDDEN, SERIAL, USER};
use bonk_hal::{Disk, SourceRead};
use serde_json::Value;

/// The reads count too: a failed enumeration returns no disk, but its reads keep the serials in
/// their `by-id` links.
pub(super) fn serials<'a>(disks: &'a [Disk], reads: Option<&'a [SourceRead]>) -> Vec<&'a str> {
    disks
        .iter()
        .filter_map(|disk| disk.serial.as_deref())
        .chain(reads.unwrap_or_default().iter().flat_map(serials_read))
        .filter(|serial| serial.chars().count() >= 4)
        .collect()
}

/// udev keys that identify a hardware unit or a user: never in a capture.
const UDEV_SENSITIVE_KEYS: [&str; 11] = [
    "ID_SERIAL",
    "ID_SERIAL_SHORT",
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

/// Keeps what replaying the enumeration needs: bus, signatures, partition types.
fn sanitize_udev(text: &str) -> String {
    text.lines()
        .map(|line| {
            if let Some(entry) = line.strip_prefix("E:")
                && let Some((key, _)) = entry.split_once('=')
                && UDEV_SENSITIVE_KEYS.contains(&key)
            {
                let token = if key.starts_with("ID_SERIAL") {
                    SERIAL
                } else {
                    HIDDEN
                };
                return format!("E:{key}={token}");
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
            line.to_owned()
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
    content
        .lines()
        .filter_map(|line| line.strip_prefix("E:ID_SERIAL_SHORT="))
        .collect()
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
            // Without an enumerated disk `redact` knows no serial: this one is masked from its source.
            if read.kind == "file" && read.path.ends_with("/serial") && read.content.is_some() {
                read.content = Some(SERIAL.to_owned());
            }
            read
        })
        .collect()
}

/// Masks serials everywhere, `by-id` ids included, and the user name as a whole path component
/// (`/run/media/alice/KEY`), so other words stay intact.
pub(super) fn redact(value: &mut Value, serials: &[&str], user: Option<&str>) {
    match value {
        Value::String(text) => {
            for serial in serials {
                if text.contains(serial) {
                    *text = text.replace(serial, SERIAL);
                }
            }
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
