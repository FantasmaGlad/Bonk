// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod advance;
mod backup;
mod burn;
mod extract;
mod format;
mod inspect;
mod repair;
mod source;
mod target;
mod translate;
mod types;
mod vault;
mod verify;
mod write;

pub use backup::{BackupDone, BackupJob, backup};
pub use burn::{
    BurnDone, BurnJob, BurnOptions, BurnRefusal, BurnedTrack, CopyCount, DiscBackupDone,
    DiscBackupJob, DiscReference, DiscReport, DiscVerifyDone, DiscVerifyJob, DriveInfo, DrivesFn,
    InsertedDisc, OpenDriveFn, Optical, OptionRefusal, Tray, UsbBurner, UsbDisc, backup_disc, burn,
    disc_room, disc_takes, is_optical_drive, optical_drives, test_discs, usb_burner, verify_disc,
};
pub use extract::{ExtractDone, ExtractReport, ExtractVerify, Extraction, Firmware};
pub use format::{FormatJob, default_filesystem, format};
pub use inspect::{ImageInspection, inspect, inspect_image};
pub use repair::{RepairJob, repair};
pub use source::{FileReader, ImageFile};
pub use types::*;
pub use vault::{
    VaultAddDone, VaultAddJob, VaultInitDone, VaultInitJob, VaultListDone, VaultListJob,
    VaultRemoveDone, VaultRemoveJob, VaultUpdateDone, VaultUpdateJob, vault_add, vault_init,
    vault_list, vault_remove, vault_update, vault_writes,
};
pub use verify::{VerifyJob, verify};
pub use write::{WriteJob, announce, normalize_sha256, precheck, write};
