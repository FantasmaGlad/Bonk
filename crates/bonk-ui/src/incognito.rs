// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_catalog::manifest::SavedReason;
use bonk_net::Leaving;

use crate::catalog::CatalogState;
use crate::model::{Effect, Effects, Focus, Message, Model, WriteState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TorSource {
    pub link: &'static str,
    pub shown: &'static str,
    missing: [&'static str; 2],
}

impl TorSource {
    pub const DESKTOP: Self = Self {
        link: "https://www.torproject.org/",
        shown: "torproject.org",
        missing: [
            "Incognito: no Tor running. Open Tor Browser and connect, or start the tor service.",
            "Incognito : aucun Tor en marche. Ouvrez le navigateur Tor et connectez-le, ou lancez le service tor.",
        ],
    };
    pub const ANDROID: Self = Self {
        link: "https://orbot.app/",
        shown: "orbot.app",
        missing: [
            "Incognito: no Tor running. Start Orbot.",
            "Incognito : aucun Tor en marche. Lancez Orbot.",
        ],
    };
}

impl Default for TorSource {
    fn default() -> Self {
        Self::DESKTOP
    }
}

impl Model {
    #[must_use]
    pub fn incognito(&self) -> bool {
        self.use_tor && self.tor.is_some() && !self.offline && !self.leaves_outside_tor()
    }

    fn leaves_outside_tor(&self) -> bool {
        self.leaving == Leaving::OutsideTor || self.proxy.testing()
    }

    #[must_use]
    pub fn closing_outside_tor(&self) -> bool {
        self.use_tor && !self.offline && self.leaves_outside_tor()
    }

    #[must_use]
    pub fn going_offline(&self) -> bool {
        self.offline
            && (self.leaving != Leaving::Nothing || self.proxy.testing() || self.transfer_leaves())
    }

    fn transfer_leaves(&self) -> bool {
        let writing = matches!(self.write, WriteState::Running { .. }) && self.write_fetches;
        writing || self.vault.leaves() || self.downloading()
    }

    #[must_use]
    pub fn to_stop(&self) -> Option<Leaving> {
        if self.offline {
            Some(Leaving::ThroughTor)
        } else {
            self.closing_outside_tor().then_some(Leaving::OutsideTor)
        }
    }

    #[must_use]
    pub fn tor_awaited(&self) -> bool {
        self.use_tor && self.tor.is_none() && !self.offline
    }

    #[must_use]
    pub fn network_closed(&self) -> bool {
        self.offline || (self.use_tor && !self.incognito())
    }

    #[must_use]
    pub fn proxy(&self) -> Option<&str> {
        self.tor.as_deref().filter(|_| self.incognito())
    }

    #[must_use]
    pub fn incognito_lock(&self) -> Option<&'static str> {
        if self.offline || (self.tor.is_none() && !self.use_tor) || !self.transfer_running() {
            return None;
        }
        Some(self.lang.pick(
            "Incognito can be switched once the current transfer ends.",
            "L'incognito pourra changer à la fin du transfert en cours.",
        ))
    }

    pub(crate) fn closed_reason(&self) -> &'static str {
        if self.closing_outside_tor() {
            self.lang.pick(
                "Incognito is starting: what was opened outside Tor is closing, nothing new leaves.",
                "L'incognito démarre : ce qui passait hors de Tor se ferme, rien de nouveau ne part.",
            )
        } else {
            self.lang.pick(
                "Waiting for Tor: incognito keeps everything off the network until it answers.",
                "En attente de Tor : l'incognito ne laisse rien partir sur le réseau avant sa réponse.",
            )
        }
    }

    fn load_catalog(&self) -> Effect {
        Effect::LoadCatalog {
            proxy: self.proxy().map(str::to_owned),
        }
    }

    pub(crate) fn read_catalog(&mut self) -> Effects {
        if self.network_closed() {
            if !matches!(self.catalog, CatalogState::Ready(_)) {
                self.catalog = CatalogState::Failed(self.closed_reason().to_owned());
            }
            return Vec::new();
        }
        self.catalog = CatalogState::Loading;
        vec![self.load_catalog()]
    }

    pub(crate) fn reload_catalog(&mut self) -> Effects {
        match self.catalog {
            _ if self.offline => Vec::new(),
            CatalogState::NotLoaded => Vec::new(),
            CatalogState::Failed(_) => self.read_catalog(),
            _ if self.network_closed() => Vec::new(),
            _ => vec![self.load_catalog()],
        }
    }

    #[must_use]
    pub fn catalog_notice(&self) -> Option<&'static str> {
        if self.catalog_saved.is_none() || !matches!(self.catalog, CatalogState::Ready(_)) {
            return None;
        }
        Some(if self.catalog_saved == Some(SavedReason::Refused) {
            self.lang.pick(
                "The catalog received is refused, its signature, its expiry or its number is wrong: the saved catalog is shown.",
                "Le catalogue reçu est refusé, sa signature, sa date limite ou son numéro ne convient pas : le catalogue enregistré est affiché.",
            )
        } else if self.use_tor && !self.closing_outside_tor() {
            self.lang.pick(
                "The catalog did not arrive through Tor: the saved catalog is shown, nothing went out directly.",
                "Le catalogue n'est pas arrivé par Tor : le catalogue enregistré est affiché, rien n'est parti en direct.",
            )
        } else {
            self.lang.pick(
                "The catalog did not arrive: the saved catalog is shown.",
                "Le catalogue n'est pas arrivé : le catalogue enregistré est affiché.",
            )
        })
    }

    #[must_use]
    pub fn can_start_incognito(&self) -> bool {
        self.incognito_at_start || self.tor.is_some()
    }

    #[must_use]
    pub fn incognito_label(&self) -> &'static str {
        if self.closing_outside_tor() {
            return self.lang.pick(
                "Incognito: closing what was opened outside Tor",
                "Incognito : fermeture de ce qui passait hors de Tor",
            );
        }
        match (&self.tor, self.use_tor) {
            (None, true) => self.lang.pick(
                "Incognito: waiting for Tor",
                "Incognito : en attente de Tor",
            ),
            (None, false) => {
                let [en, fr] = self.tor_source.missing;
                self.lang.pick(en, fr)
            }
            (Some(_), true) => self
                .lang
                .pick("Incognito on (Tor)", "Incognito activé (Tor)"),
            (Some(_), false) => self.lang.pick("Incognito off", "Incognito désactivé"),
        }
    }

    pub(crate) fn watch_tor(&self) -> Option<Effect> {
        let used = self.use_tor && !self.transfer_running();
        (!self.offline && (used || self.tor.is_none())).then_some(Effect::DetectTor)
    }

    #[must_use]
    pub fn set_leaving(&mut self, leaving: Leaving) -> Effects {
        let announced = self.incognito();
        self.leaving = leaving;
        self.once_incognito(announced)
    }

    pub(crate) fn once_incognito(&mut self, announced: bool) -> Effects {
        if !announced && self.incognito() {
            self.reload_by_the_new_route()
        } else {
            Vec::new()
        }
    }

    pub(crate) fn apply_incognito(&mut self, message: Message) -> Effects {
        match message {
            Message::TorDetected(address) => {
                let announced = self.incognito();
                self.tor = address;
                return self.once_incognito(announced);
            }
            Message::ToggleTor(on) => {
                self.focus = Some(Focus::Tor);
                return self.switch_incognito(on);
            }
            Message::OpenTorProject => {
                self.focus = Some(Focus::Tor);
                return vec![Effect::OpenLink(self.tor_source.link)];
            }
            _ => {}
        }
        Vec::new()
    }

    fn switch_incognito(&mut self, on: bool) -> Effects {
        let unreachable = self.offline || (on && self.tor.is_none());
        if on == self.use_tor || unreachable || self.incognito_lock().is_some() {
            return Vec::new();
        }
        self.use_tor = on;
        if on {
            self.once_incognito(false)
        } else {
            self.reload_by_the_new_route()
        }
    }

    fn reload_by_the_new_route(&mut self) -> Effects {
        self.catalog_saved = None;
        self.reload_catalog()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL_TOR: &str = "socks5h://127.0.0.1:9050";

    fn with_tor() -> Model {
        let mut model = Model::default();
        let _ = model.update(Message::TorDetected(Some(LOCAL_TOR.to_owned())));
        model
    }

    #[test]
    fn without_tor_the_button_enables_nothing_and_leads_to_the_project() {
        let mut model = Model::default();
        let _ = model.update(Message::ToggleTor(true));
        assert!(!model.incognito());
        assert_eq!(
            model.update(Message::OpenTorProject),
            vec![Effect::OpenLink(TorSource::DESKTOP.link)]
        );
    }

    #[test]
    fn on_android_the_missing_tor_hint_and_link_name_orbot_only() {
        let mut model = Model {
            tor_source: TorSource::ANDROID,
            ..Model::default()
        };
        assert!(!model.incognito_label().contains("Tor Browser"));
        assert_eq!(
            model.update(Message::OpenTorProject),
            vec![Effect::OpenLink("https://orbot.app/")]
        );
        assert!(!Model::default().incognito_label().contains("Orbot"));
    }

    #[test]
    fn detected_tor_turns_on_only_on_click() {
        let mut model = with_tor();
        assert!(!model.incognito());
        let _ = model.update(Message::ToggleTor(true));
        assert!(model.incognito());
        let _ = model.update(Message::ToggleTor(false));
        assert!(!model.incognito());
    }

    #[test]
    fn tor_is_looked_for_at_start_and_each_refresh_while_missing() {
        let (mut model, effects) =
            Model::new(crate::command::ViewOptions::default(), bonk_hal::Lang::En);
        assert!(effects.contains(&Effect::DetectTor));
        model.loading = false;
        assert!(model.update(Message::Tick).contains(&Effect::DetectTor));
        let _ = model.update(Message::TorDetected(Some(LOCAL_TOR.to_owned())));
        assert!(!model.update(Message::Tick).contains(&Effect::DetectTor));
        model.offline = true;
        model.tor = None;
        assert!(!model.update(Message::Tick).contains(&Effect::DetectTor));
    }

    fn set_offline(model: &mut Model, on: bool) -> Effects {
        model.update(Message::Settings(
            crate::settings::SettingsMessage::Offline(on),
        ))
    }

    fn draft() -> crate::model::WriteState {
        crate::model::WriteState::Draft {
            disk_id: "usb-a".to_owned(),
            image: String::new(),
            hash: String::new(),
            raw: false,
            mbr: true,
            chosen: std::time::Instant::now(),
        }
    }

    #[test]
    fn tor_gone_closes_the_network_instead_of_going_direct() {
        let mut model = with_tor();
        let _ = model.update(Message::ToggleTor(true));
        let _ = model.update(Message::TorDetected(None));
        assert!(model.tor_awaited() && model.network_closed());
        assert!(model.request_image("debian-13".to_owned()).is_empty());
        let _ = model.update(Message::ToggleTor(true));
        assert!(model.tor_awaited(), "asking again does not turn it off");
    }

    #[test]
    fn offline_mode_suspends_incognito_which_returns_with_the_network() {
        let mut model = with_tor();
        let _ = model.update(Message::ToggleTor(true));
        model.write = draft();
        let _ = set_offline(&mut model, true);
        assert!(!model.incognito() && model.network_closed());
        for asked in [true, false] {
            let _ = model.update(Message::ToggleTor(asked));
        }
        let through_tor = Effect::LoadCatalog {
            proxy: Some(LOCAL_TOR.to_owned()),
        };
        assert!(set_offline(&mut model, false).contains(&through_tor));
        assert!(model.incognito());
    }

    #[test]
    fn offline_is_announced_once_nothing_leaves() {
        let mut model = with_tor();
        model.lang = bonk_hal::Lang::En;
        for leaving in [Leaving::OutsideTor, Leaving::ThroughTor] {
            let _ = set_offline(&mut model, false);
            assert_eq!(model.to_stop(), None);
            let _ = model.set_leaving(leaving);
            let _ = set_offline(&mut model, true);
            assert!(model.route_line().starts_with("Route: going offline"));
            assert_eq!(model.to_stop(), Some(Leaving::ThroughTor));
            let _ = model.set_leaving(Leaving::Nothing);
            assert_eq!(model.route_line(), "Route: offline");
        }
        model.browse.download = Some(running_download());
        assert!(model.going_offline(), "a transfer goes to its end");
    }

    #[test]
    fn the_end_of_a_stopped_read_leaves_the_next_one_alone() {
        let mut model = with_tor();
        let _ = model.request_image("debian-13".to_owned());
        let _ = set_offline(&mut model, true);
        let _ = set_offline(&mut model, false);
        assert_eq!(model.request_image("debian-13".to_owned()).len(), 1);
        assert!(model.update(Message::CatalogStopped).is_empty());
        assert!(matches!(model.catalog, CatalogState::Loading));
    }

    #[test]
    fn incognito_at_start_outlives_a_start_offline() {
        let options = crate::command::ViewOptions {
            incognito: true,
            offline: true,
            ..crate::command::ViewOptions::default()
        };
        let (mut model, _) = Model::new(options, bonk_hal::Lang::En);
        model.write = draft();
        let effects = set_offline(&mut model, false);
        assert!(model.tor_awaited());
        let direct = Effect::LoadCatalog { proxy: None };
        assert!(!effects.contains(&direct), "{effects:?}");
    }

    fn running_download() -> crate::browse::DownloadState {
        crate::browse::DownloadState::Running {
            id: "debian-13".to_owned(),
            pid: None,
            step: None,
        }
    }

    #[test]
    fn a_running_transfer_keeps_the_route_it_started_with() {
        for on in [false, true] {
            let mut model = with_tor();
            let _ = model.update(Message::ToggleTor(on));
            model.browse.download = Some(running_download());
            assert!(model.update(Message::ToggleTor(!on)).is_empty());
            assert_eq!(model.incognito(), on, "during a download");
            model.browse.download = None;
            model.write = crate::model::WriteState::Running {
                disk_id: "usb-a".to_owned(),
                pid: None,
                phase: bonk_core::write::Phase::Write,
                done: 0,
                total: None,
                rate: 0.0,
                copy: None,
            };
            let _ = model.update(Message::ToggleTor(!on));
            assert_eq!(model.incognito(), on, "during a write");
            model.write = crate::model::WriteState::Idle;
            let _ = model.update(Message::ToggleTor(!on));
            assert_eq!(model.incognito(), !on);
        }
    }

    #[test]
    fn incognito_asked_closes_the_network_until_nothing_leaves_outside_tor() {
        let mut model = with_tor();
        model.lang = bonk_hal::Lang::En;
        assert_eq!(
            model.request_image("debian-13".to_owned()),
            vec![Effect::LoadCatalog { proxy: None }]
        );
        let _ = model.set_leaving(Leaving::OutsideTor);
        assert_eq!(model.incognito_lock(), None);
        assert!(model.update(Message::ToggleTor(true)).is_empty());
        assert!(model.closing_outside_tor() && model.network_closed());
        assert!(!model.incognito() && !model.tor_awaited());
        assert!(model.refuses_address("https://example.org/a.iso"));
        for shown in [model.incognito_label(), &model.route_line()] {
            assert!(shown.contains("closing what was opened outside Tor"));
        }
        let read = Message::CatalogLoaded(Err("signal: 9".to_owned()));
        assert!(model.update(read).is_empty());
        assert!(matches!(&model.catalog, CatalogState::Failed(why) if why.contains("nothing new")));
        let through_tor = Effect::LoadCatalog {
            proxy: Some(LOCAL_TOR.to_owned()),
        };
        assert_eq!(model.set_leaving(Leaving::Nothing), vec![through_tor]);
        assert!(model.incognito());
    }

    #[test]
    fn incognito_asked_can_be_given_up_before_it_starts() {
        let mut model = with_tor();
        let _ = model.set_leaving(Leaving::OutsideTor);
        let _ = model.update(Message::ToggleTor(true));
        let _ = model.update(Message::ToggleTor(false));
        assert!(!model.closing_outside_tor() && !model.network_closed());
        assert!(model.set_leaving(Leaving::Nothing).is_empty());
        assert!(!model.incognito());
    }

    #[test]
    fn tor_in_use_is_proved_again_at_each_refresh() {
        let mut model = with_tor();
        let _ = model.update(Message::ToggleTor(true));
        assert!(model.update(Message::Tick).contains(&Effect::DetectTor));
        catalog_read(&mut model, None);
        let moved = "socks5h://127.0.0.1:9051";
        assert!(
            model
                .update(Message::TorDetected(Some(moved.to_owned())))
                .is_empty()
        );
        assert_eq!(model.proxy(), Some(moved));
    }

    fn catalog_read(model: &mut Model, saved_copy: Option<SavedReason>) {
        model.catalog = CatalogState::Loading;
        let shelf = crate::catalog::Shelf {
            systems: Vec::new(),
            terms: crate::terms::Terms::default(),
            saved_copy,
        };
        let _ = model.update(Message::CatalogLoaded(Ok(shelf)));
    }

    #[test]
    fn in_incognito_every_read_goes_through_tor() {
        let mut model = with_tor();
        let _ = model.update(Message::ToggleTor(true));
        assert_eq!(model.proxy(), Some(LOCAL_TOR));
        assert_eq!(
            model.request_image("debian-13-netinst-x86_64".to_owned()),
            vec![Effect::LoadCatalog {
                proxy: Some(LOCAL_TOR.to_owned())
            }]
        );
        let disk = String::from("usb-a");
        let vault = model.run_vault(disk, crate::vault::VaultAction::Prepare, None);
        assert!(
            matches!(&vault[..], [Effect::RunVault(args)] if args.ends_with(&["--proxy".to_owned(), LOCAL_TOR.to_owned()])),
            "{vault:?}"
        );
    }

    #[test]
    fn toggling_incognito_reads_the_catalog_through_the_new_route() {
        let mut model = with_tor();
        assert!(model.update(Message::ToggleTor(true)).is_empty());
        catalog_read(&mut model, None);
        assert_eq!(
            model.update(Message::ToggleTor(false)),
            vec![Effect::LoadCatalog { proxy: None }]
        );
        catalog_read(&mut model, None);
        assert_eq!(
            model.update(Message::ToggleTor(true)),
            vec![Effect::LoadCatalog {
                proxy: Some(LOCAL_TOR.to_owned())
            }]
        );
        assert!(model.update(Message::ToggleTor(true)).is_empty());
    }

    #[test]
    fn saved_copy_says_why_it_is_shown() {
        let mut model = with_tor();
        model.lang = bonk_hal::Lang::En;
        catalog_read(&mut model, None);
        assert_eq!(model.catalog_notice(), None);
        catalog_read(&mut model, Some(SavedReason::NotReceived));
        assert!(
            model
                .catalog_notice()
                .is_some_and(|n| n.contains("did not arrive:"))
        );
        let _ = model.update(Message::ToggleTor(true));
        catalog_read(&mut model, Some(SavedReason::NotReceived));
        assert!(
            model
                .catalog_notice()
                .is_some_and(|n| n.contains("did not arrive through Tor"))
        );
        catalog_read(&mut model, Some(SavedReason::Refused));
        assert!(
            model
                .catalog_notice()
                .is_some_and(|n| n.contains("refused") && !n.contains("arrive"))
        );
    }

    #[test]
    fn a_copy_saved_by_a_direct_read_is_never_laid_on_tor() {
        let mut model = with_tor();
        let _ = model.set_leaving(Leaving::OutsideTor);
        catalog_read(&mut model, Some(SavedReason::NotReceived));
        let _ = model.update(Message::ToggleTor(true));
        let on_tor = |model: &Model| model.catalog_notice().is_some_and(|n| n.contains("Tor"));
        assert!(!on_tor(&model));
        assert!(!model.set_leaving(Leaving::Nothing).is_empty());
        assert!(model.incognito() && !on_tor(&model));
    }

    fn started_incognito() -> Model {
        let options = crate::command::ViewOptions {
            incognito: true,
            notify: false,
            ..crate::command::ViewOptions::default()
        };
        let (mut model, _) = Model::new(options, bonk_hal::Lang::En);
        model.loading = false;
        model
    }

    #[test]
    fn at_startup_nothing_leaves_before_tor() {
        let mut model = started_incognito();
        let _ = model.update(Message::TorDetected(None));
        assert!(model.tor_awaited() && model.network_closed());
        assert!(
            model
                .request_image("debian-13-netinst-x86_64".to_owned())
                .is_empty()
        );
        assert!(matches!(model.catalog, CatalogState::Failed(_)));
        assert!(model.refuses_address("https://example.org/a.iso"));
        let vault = model.run_vault("usb-a".to_owned(), crate::vault::VaultAction::Prepare, None);
        assert!(vault.is_empty());
        assert_eq!(model.incognito_label(), "Incognito: waiting for Tor");
        assert_eq!(
            model.update(Message::TorDetected(Some(LOCAL_TOR.to_owned()))),
            vec![Effect::LoadCatalog {
                proxy: Some(LOCAL_TOR.to_owned())
            }]
        );
        assert!(model.incognito() && !model.network_closed());
    }

    #[test]
    fn a_web_hash_file_waits_for_tor_like_a_web_image() {
        let mut model = started_incognito();
        let _ = model.update(Message::TorDetected(None));
        model.write = draft();
        let _ = model.update(Message::ImageInput("/home/u/a.iso".to_owned()));
        model.selected = Some("usb-a".to_owned());
        let ready = |model: &mut Model| {
            if let WriteState::Draft { chosen, .. } = &mut model.write {
                *chosen -= crate::model::WRITE_DELAY;
            }
            model.write_ready()
        };
        assert!(ready(&mut model));
        let sums = "https://example.org/SHA256SUMS";
        let _ = model.update(Message::HashInput(sums.to_owned()));
        assert!(!ready(&mut model));
        let _ = model.update(Message::TorDetected(Some(LOCAL_TOR.to_owned())));
        assert!(ready(&mut model));
    }

    #[test]
    fn tor_wait_stops_at_the_button() {
        let mut model = started_incognito();
        let _ = model.request_image("debian-13-netinst-x86_64".to_owned());
        assert_eq!(
            model.update(Message::ToggleTor(false)),
            vec![Effect::LoadCatalog { proxy: None }]
        );
        assert!(!model.network_closed());
    }

    #[test]
    fn setting_is_kept_for_later_starts() {
        let mut model = with_tor();
        assert_eq!(
            model.update(Message::Settings(
                crate::settings::SettingsMessage::IncognitoAtStart(true)
            )),
            vec![Effect::SaveSetting {
                key: "network.incognito",
                value: "true",
            }]
        );
        assert!(model.incognito_at_start && !model.use_tor);
        assert!(model.view_options().incognito);
    }

    #[test]
    fn starting_incognito_requires_a_responding_tor() {
        let set = |model: &mut Model, on| {
            model.update(Message::Settings(
                crate::settings::SettingsMessage::IncognitoAtStart(on),
            ))
        };
        let mut model = Model::default();
        assert!(!model.can_start_incognito());
        assert!(set(&mut model, true).is_empty());
        assert!(!model.incognito_at_start);
        let mut model = with_tor();
        assert!(!set(&mut model, true).is_empty());
        let _ = model.update(Message::TorDetected(None));
        assert!(model.can_start_incognito(), "turning it off stays possible");
        assert!(!set(&mut model, false).is_empty());
        assert!(!model.incognito_at_start);
    }
}
