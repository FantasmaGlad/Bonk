// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io;

use crate::image::Access;

mod client;
mod server;
#[cfg(test)]
mod tests;

pub(in crate::platform) use client::*;
pub(in crate::platform) use server::*;

const HELPER_COMMAND: &str = "elevated-helper";

fn access_name(access: Access) -> &'static str {
    match access {
        Access::ReadOnly => "ro",
        Access::ReadWrite => "rw",
    }
}

fn denied(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message.into())
}
