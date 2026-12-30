// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::{Access, Disk, Elevation, OpenTargetError, TargetIdentity, identify, is_user_mount};
use bonk_optical::{BLOCK, BurnOptions, Burner, Drive, Family, Fit, KINDS, OpticalError};

use super::disc::refused;
use super::{Optical, listed};
use crate::errors::Code;
use crate::job::target::map_open_target;
use crate::job::types::{Deps, JobError, fail};

const ERASE: &str = "add --erase to erase it before the burn";

pub(super) fn check(
    drive: &Drive,
    bytes: u64,
    options: BurnOptions,
    optical: &Optical,
) -> Result<Fit, JobError> {
    let refusal = |e| refused_disc(e, drive, bytes, options.test);
    let mut burner = (optical.open)(drive, Access::ReadOnly).map_err(refusal)?;
    burner.check(bytes, options).map_err(refusal)
}

pub(super) fn room(drive: &Drive, optical: &Optical) -> Option<u64> {
    let erasing = BurnOptions {
        erase: true,
        test: false,
        speed: None,
    };
    let inserted =
        (optical.open)(drive, Access::ReadOnly).and_then(|mut burner| burner.check(0, erasing));
    match inserted {
        Ok(fit) => Some(u64::from(fit.free_blocks) * BLOCK as u64),
        Err(error) => {
            log::info!(
                "{}: no disc to measure, the capacity of its kind counts: {error}",
                drive.id
            );
            super::report::capacity(drive)
        }
    }
}

pub(super) fn open_to_burn(
    drive: &Drive,
    elevation: Elevation,
    optical: &Optical,
    deps: &Deps<'_>,
) -> Result<(Burner, Vec<String>), JobError> {
    let mut found = told_apart(drive, listed(optical)?)?;
    if (deps.io.cancelled)() {
        return Err(untouched());
    }
    let mut unmounted = Vec::new();
    if !found.mount_points.is_empty() {
        unmounted = unmount(&found, elevation, deps)?;
        found = told_apart(drive, listed(optical)?)?;
    }
    let burner =
        (optical.open)(&found, Access::ReadWrite).map_err(|e| refused(e, Code::DiscRefused))?;
    Ok((burner, unmounted))
}

pub(super) fn untouched() -> JobError {
    fail(
        Code::Cancelled,
        "cancelled before the burn: the disc was neither burned nor erased",
    )
}

pub(super) fn told_apart(drive: &Drive, mut drives: Vec<Drive>) -> Result<Drive, JobError> {
    let disks: Vec<Disk> = drives.iter().map(Drive::as_disk).collect();
    let expected = TargetIdentity::from(&drive.as_disk());
    let path = &identify(&expected, &disks)
        .map_err(|error| refused_drive(error, &drive.id))?
        .path;
    drives
        .iter()
        .position(|found| found.path == *path)
        .map(|at| drives.swap_remove(at))
        .ok_or_else(|| refused_drive(OpenTargetError::NotFound(drive.id.clone()), &drive.id))
}

fn refused_drive(error: OpenTargetError, id: &str) -> JobError {
    let message = match &error {
        OpenTargetError::NotFound(_) => format!("the optical drive {id} is no longer connected"),
        OpenTargetError::Indistinct(_) => format!(
            "another connected optical drive looks the same as '{id}' and the system does not tell their ports apart: unplug the other one, then choose the drive again"
        ),
        OpenTargetError::IdentityChanged { .. } => {
            format!("another optical drive now carries the identifier {id}: choose the drive again")
        }
        OpenTargetError::Refused(_) | OpenTargetError::Unmount(_) => error.to_string(),
    };
    fail(map_open_target(error).code, message)
}

fn unmount(drive: &Drive, elevation: Elevation, deps: &Deps<'_>) -> Result<Vec<String>, JobError> {
    if let Some(system) = drive
        .mount_points
        .iter()
        .find(|mount| !is_user_mount(mount, drive.bus))
    {
        return Err(fail(
            Code::TargetRefused,
            format!(
                "the disc is mounted on {system}, a system mount point: Bonk does not unmount it"
            ),
        ));
    }
    (deps.io.unmount)(&drive.as_disk(), elevation).map_err(map_open_target)
}

fn refused_disc(error: OpticalError, drive: &Drive, bytes: u64, test: bool) -> JobError {
    let advice = match error {
        OpticalError::NeedsErase => Some(ERASE.to_owned()),
        OpticalError::NotBlank | OpticalError::TooSmall { .. } => {
            Some(alternative(drive, bytes, test))
        }
        _ => None,
    };
    let mut refusal = refused(error, Code::DiscRefused);
    if let Some(advice) = advice {
        refusal.message = format!("{}: {advice}", refusal.message);
    }
    refusal
}

fn alternative(drive: &Drive, bytes: u64, test: bool) -> String {
    let records =
        |mmc: u16| drive.records.is_empty() || drive.records.iter().any(|kind| kind.mmc == mmc);
    let burns = |family: &Family| {
        KINDS
            .iter()
            .any(|kind| kind.family == *family && (!test || kind.tested()) && records(kind.mmc))
    };
    let holding: Vec<&str> = Family::ALL
        .into_iter()
        .filter(|family| {
            burns(family) && u64::from(family.largest_blocks()) * BLOCK as u64 >= bytes
        })
        .map(Family::label)
        .collect();
    match holding.split_last() {
        None => "no disc this drive burns holds the image".to_owned(),
        Some((last, [])) => format!("insert a blank {last}"),
        Some((last, rest)) => format!("insert a blank {} or {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use bonk_hal::Bus;
    use bonk_optical::KINDS;

    use super::*;

    fn recording(profiles: &[u16]) -> Drive {
        Drive {
            id: "usb-Test_Burner_0001-0:0".to_owned(),
            path: "/dev/sr9".to_owned(),
            model: "Test Burner".to_owned(),
            bus: Bus::Usb,
            serial: None,
            location: None,
            records: KINDS
                .iter()
                .filter(|kind| profiles.contains(&kind.mmc))
                .collect(),
            disc: None,
            mount_points: Vec::new(),
        }
    }

    #[test]
    fn the_alternative_names_the_discs_the_drive_burns_that_hold_the_image() {
        let cd_dvd = recording(&[0x09, 0x0A, 0x11, 0x1B, 0x2B]);
        let gigabyte = 1 << 30;
        assert_eq!(
            alternative(&cd_dvd, 1 << 20, false),
            "insert a blank CD, DVD or DVD DL"
        );
        assert_eq!(
            alternative(&cd_dvd, gigabyte, false),
            "insert a blank DVD or DVD DL"
        );
        assert_eq!(
            alternative(&cd_dvd, 6 * gigabyte, false),
            "insert a blank DVD DL"
        );
        assert_eq!(
            alternative(&cd_dvd, 20 * gigabyte, false),
            "no disc this drive burns holds the image"
        );
        assert_eq!(
            alternative(&recording(&[0x09, 0x41]), 20 * gigabyte, false),
            "insert a blank BD"
        );
        assert_eq!(
            alternative(&recording(&[]), 20 * gigabyte, false),
            "insert a blank BD"
        );
    }

    #[test]
    fn a_test_burn_names_only_the_discs_it_takes() {
        let cd_dvd = recording(&[0x09, 0x0A, 0x11, 0x1B, 0x2B]);
        assert_eq!(
            alternative(&cd_dvd, 1 << 20, true),
            "insert a blank CD or DVD"
        );
        assert_eq!(
            alternative(&recording(&[0x09, 0x41]), 1 << 20, true),
            "insert a blank CD"
        );
        assert_eq!(
            alternative(&recording(&[0x1B, 0x41]), 1 << 20, true),
            "no disc this drive burns holds the image"
        );
    }

    #[test]
    fn a_refused_disc_carries_its_alternative() {
        let cd = recording(&[0x09]);
        let refusal = refused_disc(OpticalError::NotBlank, &cd, 1 << 20, false);
        assert_eq!(refusal.code, Code::DiscRefused);
        assert_eq!(
            refusal.message,
            "the disc is already written: insert a blank CD"
        );
        let refusal = refused_disc(OpticalError::NeedsErase, &cd, 1 << 20, false);
        assert_eq!(
            refusal.message,
            "the rewritable disc already holds data: add --erase to erase it before the burn"
        );
        let refusal = refused_disc(OpticalError::NoDisc, &cd, 1 << 20, false);
        assert_eq!(refusal.message, "the drive holds no disc");
    }
}
