mod disc;
mod drive;
mod error;
#[cfg(target_os = "linux")]
mod linux;
mod mmc;
mod scsi;
#[cfg(any(test, feature = "testing"))]
pub mod sim;

pub use disc::{Disc, DiscState, Family, KINDS, Kind, Recording};
pub use drive::Drive;
pub use error::OpticalError;
pub use mmc::{BLOCK, BurnOptions, Burned, DiscInfo, Fit, Mmc, Phase, Reload, Status, TrackInfo};
pub use scsi::{Data, Scsi, ScsiError, Sense};

pub use bonk_hal::Access;

pub type Burner = Mmc<Box<dyn Scsi + Send>>;

#[cfg(target_os = "linux")]
pub fn drives() -> Result<Vec<Drive>, OpticalError> {
    linux::drives(&bonk_hal::linux::LinuxRoots::system())
}

#[cfg(not(target_os = "linux"))]
pub fn drives() -> Result<Vec<Drive>, OpticalError> {
    Err(OpticalError::Unsupported)
}

#[cfg(target_os = "linux")]
pub fn open(drive: &Drive, access: Access) -> Result<Burner, OpticalError> {
    let transport: Box<dyn Scsi + Send> = Box::new(linux::SgDrive::open(&drive.path, access)?);
    Ok(Mmc::new(transport))
}

#[cfg(not(target_os = "linux"))]
pub fn open(_drive: &Drive, _access: Access) -> Result<Burner, OpticalError> {
    Err(OpticalError::Unsupported)
}
