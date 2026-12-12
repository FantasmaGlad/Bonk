use bonk_ops::job::{DriveInfo, Optical, optical_drives};

pub(super) fn list() -> Result<Vec<DriveInfo>, String> {
    optical_drives(&Optical::system()).map_err(|error| error.message)
}
