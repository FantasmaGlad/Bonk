// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::PathBuf;
use std::time::{Duration, Instant};

use bonk_core::write::Phase;
use bonk_hal::{Disk, Lang};

use crate::command::ViewOptions;
use crate::event::{Event, Outcome};

mod events;
mod queries;

pub use events::*;

pub const REFRESH_EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Enumerate,
    LoadCatalog {
        proxy: Option<String>,
    },
    DetectTor,
    Copy(String),
    PickImage,
    SaveSetting {
        key: &'static str,
        value: &'static str,
    },
    Relaunch {
        key: &'static str,
        value: &'static str,
    },
    StartWrite(Vec<String>),
    CancelWrite(u32),
    Exit,
    ScrollList(f32),
    ScrollMenu(f32),
    RunVault(Vec<String>),
    RunDownload(Vec<String>),
    PickVaultIso,
    ListKept,
    RemoveKept(String),
    InspectImage(String),
    OpenLink(&'static str),
    TestProxy(Option<bonk_net::Secret>),
    SaveProxy(Option<bonk_net::Secret>),
    PauseProxy(bool),
}

impl Effect {
    #[must_use]
    pub fn save_flag(key: &'static str, on: bool) -> Self {
        Self::SaveSetting {
            key,
            value: if on { "true" } else { "false" },
        }
    }
}

pub type Effects = Vec<Effect>;

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Loaded(Result<Vec<Disk>, String>),
    ToggleInternal(bool),
    ToggleVirtual(bool),
    ToggleAll(bool),
    Select(String),
    ToggleDetails,
    Nav(Nav),
    Copy,
    ImageInput(String),
    HashInput(String),
    ToggleRaw(bool),
    TorDetected(Option<String>),
    ToggleTor(bool),
    OpenTorProject,
    Browse(crate::browse::BrowseMessage),
    ToggleMbr(bool),
    BrowseImage,
    ImageSubmitted,
    FieldSubmitted,
    FilterOpened,
    ImagePicked(Option<PathBuf>),
    DeviceFile { path: PathBuf, name: Option<String> },
    Inspected(String, Option<serde_json::Value>),
    ToggleMenu,
    MenuCategory(Option<String>),
    MenuBase(Option<String>),
    MenuSystem(Option<String>),
    MenuSearch(String),
    MenuArch(Option<String>),
    CatalogLoaded(Result<crate::catalog::Shelf, String>),
    CatalogStopped,
    MenuChose(Box<crate::catalog::Choice>),
    ToggleAdvanced,
    Clock,
    StartWrite,
    CancelWrite,
    StopSent(u32),
    CloseRequested,
    KeepGoing,
    CancelAndClose,
    DismissWrite,
    ConfirmInternal,
    CloseInternal,
    Write(Event),
    Vault(crate::vault::VaultMessage),
    Burn(crate::burn::BurnMessage),
    Settings(crate::settings::SettingsMessage),
    Library(crate::library::LibraryMessage),
    Proxy(crate::proxy::ProxyMessage),
    RequestImage(String),
}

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
    System(String),
    CloseSystem,
    Variant(String),
    Anyway(String),
    Download(String),
    DownloadAction,
    KeptWrite(String),
    KeptRemove(String),
    LanguageMenu,
    Language(crate::settings::LangChoice),
    Theme(crate::settings::ThemeChoice),
    Internal,
    Virtual,
    All,
    Offline,
    IncognitoAtStart,
    ProxyTest,
    ProxySave,
    ProxyPause,
    ProxyRemove,
    Notify,
    Privacy,
    Disk(String),
    Details,
    Image,
    Browse,
    Hash,
    Menu,
    Advanced,
    Tor,
    Raw,
    Mbr,
    Erase,
    Test,
    Speed,
    Copies,
    Verify,
    Action,
    Copy,
    KeepGoing,
    CancelAndClose,
}

impl Focus {
    #[must_use]
    pub fn is_field(&self) -> bool {
        matches!(
            self,
            Self::CatalogSearch | Self::Image | Self::Hash | Self::Speed | Self::Copies
        )
    }
}

pub const WRITE_DELAY: Duration = Duration::from_secs(3);

#[derive(Debug, Default)]
pub enum WriteState {
    #[default]
    Idle,
    Draft {
        disk_id: String,
        image: String,
        hash: String,
        raw: bool,
        mbr: bool,
        chosen: Instant,
    },
    Running {
        disk_id: String,
        pid: Option<u32>,
        phase: Phase,
        done: u64,
        total: Option<u64>,
        rate: f64,
        copy: Option<bonk_core::write::CopyNumber>,
    },
    Finished {
        disk_id: String,
        outcome: Outcome,
    },
}

#[derive(Debug, Default)]
pub struct Model {
    pub disks: Vec<Disk>,
    pub loading: bool,
    pub answered: bool,
    pub error: Option<String>,
    pub show_internal: bool,
    pub allow_virtual: bool,
    pub show_all: bool,
    pub selected: Option<String>,
    pub details: bool,
    pub focus: Option<Focus>,
    pub write: WriteState,
    pub write_fetches: bool,
    pub writing: crate::writing::Writing,
    pub stops: Vec<crate::stop::Stop>,
    pub last_job: Option<crate::stop::Job>,
    pub closing: crate::closing::Closing,
    pub device_image: Option<crate::source::DeviceImage>,
    pub confirming_internal: bool,
    pub catalog: crate::catalog::CatalogState,
    pub catalog_retry: crate::catalog::Retry,
    pub catalog_saved: Option<bonk_catalog::manifest::SavedReason>,
    pub leaving: bonk_net::Leaving,
    pub offline: bool,
    pub terms: crate::terms::Terms,
    pub menu_filter: crate::catalog::MenuFilter,
    pub tor: Option<String>,
    pub tor_source: crate::incognito::TorSource,
    pub one_task: bool,
    pub incognito_at_start: bool,
    pub proxy: crate::proxy::ProxyForm,
    pub notify: bool,
    pub lang: Lang,
    pub system_lang: Lang,
    pub use_tor: bool,
    pub menu_open: bool,
    pub menu_index: usize,
    pub advanced: bool,
    pub auto_select: bool,
    pub auto_selected: Option<String>,
    pub requested: Option<String>,
    pub inspection: Option<crate::inspect::Inspection>,
    pub vault: crate::vault::VaultState,
    pub vault_disk: Option<Disk>,
    pub vault_left: Option<crate::vault::Left>,
    pub vault_pick: Option<String>,
    pub burn: crate::burn::BurnState,
    pub library: crate::library::LibraryState,
    pub browse: crate::browse::BrowseState,
    pub screen: crate::settings::Screen,
    pub lang_choice: crate::settings::LangChoice,
    pub languages_open: bool,
    pub theme_choice: crate::settings::ThemeChoice,
    pub dark: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requested<'a> {
    Waiting,
    Ready(&'a crate::catalog::Choice),
    NotWritable(&'a crate::catalog::Choice),
    Unknown,
    CatalogFailed,
}

impl WriteState {
    pub fn set_image(&mut self, new: String) {
        if let Self::Draft { image, chosen, .. } = self {
            if image.trim() != new.trim() {
                *chosen = Instant::now();
            }
            *image = new;
        }
    }

    pub fn disk_id(&self) -> Option<&str> {
        match self {
            Self::Idle => None,
            Self::Draft { disk_id, .. }
            | Self::Running { disk_id, .. }
            | Self::Finished { disk_id, .. } => Some(disk_id),
        }
    }
}

impl Model {
    #[must_use]
    pub fn new(initial: ViewOptions, lang: Lang) -> (Self, Effects) {
        let model = Self {
            lang,
            system_lang: lang,
            loading: true,
            auto_select: true,
            show_internal: initial.show_internal,
            allow_virtual: initial.allow_virtual,
            show_all: initial.show_all,
            offline: initial.offline,
            advanced: initial.offline,
            incognito_at_start: initial.incognito,
            notify: initial.notify,
            use_tor: initial.incognito,
            ..Self::default()
        };
        let mut effects = vec![Effect::Enumerate];
        effects.extend(model.watch_tor());
        (model, effects)
    }

    pub fn update(&mut self, message: Message) -> Effects {
        let event = ui_event(&message);
        let layout = self.layout();
        let mut effects = self.apply(message);
        effects.extend(self.settle_closing());
        if self.layout() != layout {
            self.restart_delay();
        }
        self.close_stale_languages();
        if let Some((name, detail)) = event {
            let commands = self.logged_equivalents();
            let focus = format!("{:?}", self.focus);
            log::debug!(
                target: "bonk::gui",
                event = name, detail = detail.as_str(), focus = focus.as_str(),
                selected = self.selected.as_deref().unwrap_or(""), equivalent = commands.as_str();
                "ui event"
            );
        }
        effects
    }
}
