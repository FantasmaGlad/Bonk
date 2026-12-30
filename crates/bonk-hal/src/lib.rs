// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

pub mod appearance;
pub mod awake;
pub mod browser;
pub mod console;
pub mod describe;
pub mod disk;
pub mod enumerate;
pub mod freebsd_facts;
pub mod image;
pub mod interrupt;
pub mod lang;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod macos_facts;
#[cfg(target_os = "linux")]
pub mod node;
pub mod notify;
pub mod paths;
pub mod platform;
pub mod private_file;
pub mod redact;
pub mod safety;
pub mod target;
mod twins;
pub mod uncached;
#[cfg(any(target_os = "linux", target_os = "android"))]
pub mod usbfs;
pub mod windows_facts;

pub use describe::{bus_label, kind_label, state_label, verdict_badge};
pub use disk::{Bus, Disk, DiskKind, Partition};
pub use enumerate::{
    EnumerateError, SourceRead, UDEV_DATA, enumerate_disks, enumerate_disks_from_capture,
    enumerate_disks_recorded,
};
pub use image::{Access, FileDevice, same_file};
pub use lang::{Lang, either, format_size};
#[cfg(target_os = "linux")]
pub use node::BlockNode;
pub use platform::{Elevation, OpenedDisk, Platform};
#[cfg(any(target_os = "linux", target_os = "android"))]
pub use platform::{HandedOver, handed_over, usb_id};
pub use safety::{
    Eligibility, Exclusion, FilterOptions, HiddenReason, RuleTrace, Warning, evaluate,
    evaluate_traced, is_user_mount,
};
pub use target::{
    OpenTargetError, TargetIdentity, identify, mount_points, pick, reverify, reverify_held,
};
