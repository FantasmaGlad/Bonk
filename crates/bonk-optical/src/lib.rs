// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod disc;
mod drive;
mod error;
#[cfg(target_os = "linux")]
mod linux;
mod mmc;
mod scsi;
#[cfg(any(test, feature = "testing"))]
pub mod sim;
mod usb;

pub use disc::{Disc, DiscState, Family, KINDS, Kind, Recording, test_discs};
pub use drive::Drive;
pub use error::OpticalError;
pub use mmc::{
    BLOCK, BurnOptions, Burned, DiscInfo, Fit, Mmc, OptionRefusal, Phase, Reload, Status, TrackInfo,
};
pub use scsi::{Data, Scsi, ScsiError, Sense};
pub use usb::{BulkScsi, usb_drive};

pub use bonk_hal::Access;

pub type Burner = Mmc<Box<dyn Scsi + Send>>;

pub fn drives() -> Result<Vec<Drive>, OpticalError> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if let Some(handed) = usb::termux::drives() {
        return handed;
    }
    #[cfg(target_os = "linux")]
    {
        linux::drives(&bonk_hal::linux::LinuxRoots::system())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err(OpticalError::Unsupported)
    }
}

pub fn open(drive: &Drive, access: Access) -> Result<Burner, OpticalError> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if let Some(handed) = usb::termux::open(drive) {
        return handed;
    }
    #[cfg(target_os = "linux")]
    {
        let transport: Box<dyn Scsi + Send> = Box::new(linux::SgDrive::open(&drive.path, access)?);
        Ok(Mmc::new(transport))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (drive, access);
        Err(OpticalError::Unsupported)
    }
}
