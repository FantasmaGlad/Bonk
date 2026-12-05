use super::ProxyAddress;

/// The proxy a window starts with, and where it comes from: the window repairs only its own setting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ProxySetting {
    #[default]
    None,
    Saved(ProxyAddress),
    /// `BONK_PROXY`, which outranks the saved setting.
    Variable(ProxyAddress),
    /// Saved but unused: connections go direct until it resumes.
    Paused(ProxyAddress),
    /// The setting cannot be read or honoured: the network stays closed until it is repaired.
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
