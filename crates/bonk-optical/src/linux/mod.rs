mod sg;
#[cfg(test)]
mod tests;

use bonk_hal::linux::{LinuxRoots, UdevRecord, devices};

use crate::disc::{Disc, DiscState, KINDS, Kind, Recording};
use crate::drive::Drive;
use crate::error::OpticalError;

pub(crate) use sg::SgDrive;

pub(crate) fn drives(roots: &LinuxRoots) -> Result<Vec<Drive>, OpticalError> {
    let found = devices(roots, |udev| udev.prop("ID_CDROM") == Some("1"))
        .map_err(OpticalError::Enumerate)?;
    Ok(found
        .into_iter()
        .map(|device| Drive {
            records: records(&device.udev),
            disc: disc(&device.udev, device.size_bytes),
            id: device.id,
            path: device.path,
            model: device.model,
            bus: device.bus,
            mount_points: device.mount_points,
        })
        .collect())
}

fn flag(udev: &UdevRecord, prefix: &str, profile: &str) -> bool {
    udev.prop(&format!("{prefix}_{profile}")) == Some("1")
}

fn records(udev: &UdevRecord) -> Vec<&'static Kind> {
    let mut kinds: Vec<&'static Kind> = KINDS
        .iter()
        .filter(|kind| kind.recording != Recording::Pressed && flag(udev, "ID_CDROM", kind.profile))
        .collect();
    kinds.dedup_by_key(|kind| kind.label);
    kinds
}

fn disc(udev: &UdevRecord, size_bytes: Option<u64>) -> Option<Disc> {
    (udev.prop("ID_CDROM_MEDIA") == Some("1")).then(|| Disc {
        kind: KINDS
            .iter()
            .find(|kind| flag(udev, "ID_CDROM_MEDIA", kind.profile)),
        state: udev
            .prop("ID_CDROM_MEDIA_STATE")
            .and_then(DiscState::from_udev),
        volume: udev.prop("ID_FS_LABEL").map(str::to_owned),
        size_bytes,
    })
}
