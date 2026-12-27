// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::ProxyAddress;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ProxySetting {
    #[default]
    None,
    Saved(ProxyAddress),
    Variable(ProxyAddress),
    Paused(ProxyAddress),
    Unusable(String),
}

impl ProxySetting {
    #[must_use]
    pub fn address(&self) -> Option<&ProxyAddress> {
        match self {
            Self::Saved(address) | Self::Variable(address) => Some(address),
            Self::None | Self::Paused(_) | Self::Unusable(_) => None,
        }
    }
}
