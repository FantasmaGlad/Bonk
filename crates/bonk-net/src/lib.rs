// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![forbid(unsafe_code)]

mod client;
mod proxy;
mod roots;
mod route;
mod secret;
pub mod tor;

pub use client::{Client, agent, outside_tor, stop_outside_tor};
pub use proxy::{ProxyAddress, ProxyError, ProxySetting, Scheme, socks5h_instead};
pub use route::{
    Blocked, block, route_direct, route_through, route_through_tor, shown as route_shown, through,
};
pub use secret::Secret;
