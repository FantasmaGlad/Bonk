// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![forbid(unsafe_code)]

pub mod analysis;
pub mod block;
pub mod boot;
mod budget;
mod bytes;
pub mod codec;
pub mod date;
pub mod digest;
pub mod efi;
pub mod eltorito;
pub mod fat;
pub mod format;
pub mod hybrid;
pub mod iso9660;
pub mod msc;
pub mod partition;
pub mod pe;
pub mod read_at;
pub mod repair;
pub mod route;
pub mod trace;
pub mod udf;
pub mod vault;
pub mod wim;
pub mod write;

pub use block::{
    BlockDevice, BlockError, DEFAULT_BLOCK_SIZE, MemoryDevice, check_access, check_geometry,
};
