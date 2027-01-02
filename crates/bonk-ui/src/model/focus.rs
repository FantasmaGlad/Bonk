// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::browse::FilterKind;
use crate::catalog::MenuKind;
use crate::model::Model;
use crate::settings::{LangChoice, ThemeChoice};
use crate::vault::VaultButton;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Next,
    Previous,
    Activate,
    Up,
    Down,
    Escape,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    Settings,
    CloseSettings,
    Library,
    CloseLibrary,
    Catalog,
    CloseCatalog,
    CatalogSearch,
    CatalogFilter(FilterKind),
    System(String),
    CloseSystem,
    Variant(String),
    Anyway(String),
    Download(String),
    DownloadAction,
    KeptWrite(String),
    KeptRemove(String),
    LanguageMenu,
    Language(LangChoice),
    Theme(ThemeChoice),
    Internal,
    Virtual,
    All,
    Offline,
    IncognitoAtStart,
    ProxyAddress,
    ProxyUser,
    ProxyPassword,
    ProxyTest,
    ProxySave,
    ProxyPause,
    ProxyKeep,
    ProxyRemove,
    Notify,
    Privacy,
    Disk(String),
    Details,
    Image,
    Browse,
    Hash,
    Menu,
    MenuSearch,
    MenuFilter(MenuKind),
    Advanced,
    Tor,
    Raw,
    Mbr,
    Erase,
    Test,
    Speed,
    Copies,
    Verify,
    Vault(VaultButton),
    Action,
    Copy,
    GiveUp,
    EraseInternal,
    KeepGoing,
    CancelAndClose,
}

impl Focus {
    pub const FIELDS: [(Self, &'static str); 9] = [
        (Self::Image, "image"),
        (Self::Hash, "hash"),
        (Self::Speed, "speed"),
        (Self::Copies, "copies"),
        (Self::MenuSearch, "menu-search"),
        (Self::CatalogSearch, "catalog-search"),
        (Self::ProxyAddress, "proxy-address"),
        (Self::ProxyUser, "proxy-user"),
        (Self::ProxyPassword, "proxy-password"),
    ];

    #[must_use]
    pub fn field(&self) -> Option<&'static str> {
        Self::FIELDS
            .iter()
            .find(|(field, _)| field == self)
            .map(|(_, name)| *name)
    }

    #[must_use]
    pub fn is_field(&self) -> bool {
        self.field().is_some()
    }
}

impl Model {
    #[must_use]
    pub fn shows_focus(&self, target: &Focus) -> bool {
        self.focus_shown && self.focus.as_ref() == Some(target)
    }
}
