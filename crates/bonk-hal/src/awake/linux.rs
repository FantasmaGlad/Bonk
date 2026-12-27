// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::os::fd::OwnedFd;

use zbus::{Connection, block_on};

const SERVICE: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const WHAT: &str = "sleep:idle";
const WHO: &str = "Bonk";
const MODE: &str = "block";

pub(super) fn inhibit(why: &str) -> zbus::Result<OwnedFd> {
    let connection = block_on(Connection::system())?;
    let reply = block_on(connection.call_method(
        Some(SERVICE),
        PATH,
        Some(MANAGER),
        "Inhibit",
        &(WHAT, WHO, why, MODE),
    ))?;
    let lock: zbus::wire::OwnedFd = reply.body().deserialize()?;
    Ok(lock.into())
}
