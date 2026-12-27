// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod address;
mod credentials;
mod endpoint;
mod error;
mod percent;
mod scheme;
mod setting;
#[cfg(test)]
mod tests;

pub use address::ProxyAddress;
pub use error::ProxyError;
pub use scheme::{Scheme, socks5h_instead};
pub use setting::ProxySetting;
