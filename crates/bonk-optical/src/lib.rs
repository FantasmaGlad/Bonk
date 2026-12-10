mod disc;
mod drive;
mod error;
#[cfg(target_os = "linux")]
mod linux;
mod mmc;
mod scsi;

pub use disc::{Disc, DiscState, Family, KINDS, Kind, Recording};
pub use drive::Drive;
pub use error::OpticalError;
pub use mmc::{BLOCK, Burned, DiscInfo, Mmc, Phase, Status, TrackInfo};
pub use scsi::{Data, Scsi, ScsiError, Sense};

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
pub fn open(drive: &Drive) -> Result<Burner, OpticalError> {
    let transport: Box<dyn Scsi + Send> = Box::new(linux::SgDrive::open(&drive.path)?);
    Ok(Mmc::new(transport))
}

#[cfg(not(target_os = "linux"))]
pub fn open(_drive: &Drive) -> Result<Burner, OpticalError> {
    Err(OpticalError::Unsupported)
}

pub fn writable_bytes(drive: &Drive) -> Result<u64, OpticalError> {
    let blocks = open(drive)?.free_blocks()?;
    Ok(u64::from(blocks) * BLOCK as u64)
}
