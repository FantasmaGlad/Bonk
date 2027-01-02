// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_hal::Lang;
use bonk_net::ProxySetting;

use super::{ProxyNotice, ProxyStatus};
use crate::model::Model;

pub struct ProxyLabels {
    pub title: &'static str,
    pub description: &'static str,
    pub address: &'static str,
    pub user: &'static str,
    pub password: &'static str,
}

impl Model {
    #[must_use]
    pub fn proxy_labels(&self) -> ProxyLabels {
        let lang = self.lang;
        ProxyLabels {
            title: lang.pick("Proxy relay", "Relais proxy"),
            description: lang.pick(
                "Every connection of Bonk goes through this proxy, from each start; if it does not answer, nothing leaves directly. socks5h://, http:// or https://, IPv4, [IPv6] or a name. The proxy resolves the names, so a proxy that only reaches IPv6 still works.",
                "Chaque connexion de Bonk passe par ce proxy, dès chaque démarrage ; s'il ne répond pas, rien ne part en direct. socks5h://, http:// ou https://, IPv4, [IPv6] ou un nom. Le proxy résout les noms : un proxy qui ne sort qu'en IPv6 fonctionne aussi.",
            ),
            address: lang.pick(
                "socks5h://host:port, http://host:port or https://host:port",
                "socks5h://hôte:port, http://hôte:port ou https://hôte:port",
            ),
            user: lang.pick("User (optional)", "Utilisateur (facultatif)"),
            password: lang.pick("Password (optional)", "Mot de passe (facultatif)"),
        }
    }

    #[must_use]
    pub fn route_line(&self) -> String {
        let lang = self.lang;
        if self.offline {
            return self.offline_line().to_owned();
        }
        if self.incognito() {
            return lang.pick("Route: Tor", "Route : Tor").to_owned();
        }
        if self.closing_outside_tor() {
            return lang
                .pick(
                    "Route: closing what was opened outside Tor, nothing new leaves",
                    "Route : fermeture de ce qui passait hors de Tor, rien de nouveau ne part",
                )
                .to_owned();
        }
        if self.tor_awaited() {
            return lang
                .pick(
                    "Route: waiting for Tor, nothing leaves",
                    "Route : en attente de Tor, rien ne part",
                )
                .to_owned();
        }
        match &self.proxy.saved {
            ProxySetting::None => lang.pick("Route: direct", "Route : directe").to_owned(),
            ProxySetting::Paused(_) => lang
                .pick(
                    "Route: direct, proxy paused",
                    "Route : directe, proxy en pause",
                )
                .to_owned(),
            ProxySetting::Saved(address) | ProxySetting::Variable(address) => format!(
                "{} {}://{}:{}",
                lang.pick("Route: proxy", "Route : proxy"),
                address.scheme(),
                address.host(),
                address.port()
            ),
            ProxySetting::Unusable(_) => lang
                .pick(
                    "Route: network closed, proxy setting to repair",
                    "Route : réseau fermé, réglage du proxy à réparer",
                )
                .to_owned(),
        }
    }

    fn offline_line(&self) -> &'static str {
        if self.going_offline() {
            self.lang.pick(
                "Route: going offline, what was under way is ending, nothing new leaves",
                "Route : passage hors ligne, ce qui était en cours se termine, rien de nouveau ne part",
            )
        } else {
            self.lang.pick("Route: offline", "Route : hors ligne")
        }
    }

    #[must_use]
    pub fn proxy_in_use(&self) -> String {
        let lang = self.lang;
        match &self.proxy.saved {
            ProxySetting::None => lang
                .pick("No proxy: connections are direct.", "Aucun proxy : connexions directes.")
                .to_owned(),
            ProxySetting::Saved(address) => format!("{} {address}", lang.pick("In use:", "En service :")),
            ProxySetting::Paused(address) => format!(
                "{} {address}. {}",
                lang.pick("Paused:", "En pause :"),
                lang.pick(
                    "Connections are direct until it resumes.",
                    "Connexions directes jusqu'à la reprise.",
                )
            ),
            ProxySetting::Variable(address) => format!(
                "{} {address}. {}",
                lang.pick("In use, from BONK_PROXY:", "En service, depuis BONK_PROXY :"),
                lang.pick(
                    "The variable outranks the setting, which stays read-only here.",
                    "La variable passe avant le réglage, en lecture seule ici.",
                )
            ),
            ProxySetting::Unusable(reason) => format!(
                "{} {reason}",
                lang.pick(
                    "Setting refused, the network stays closed until it is replaced or removed:",
                    "Réglage refusé, le réseau reste fermé tant qu'il n'est pas remplacé ou retiré :",
                )
            ),
        }
    }

    #[must_use]
    pub fn proxy_status(&self) -> Option<String> {
        let lang = self.lang;
        if self.incognito() {
            return Some(
                lang.pick(
                    "Incognito is on: Tor carries everything, the proxy waits.",
                    "Incognito actif : Tor transporte tout, le proxy attend.",
                )
                .to_owned(),
            );
        }
        if self.use_tor && !self.offline {
            return Some(
                lang.pick(
                    "Incognito asked: nothing new leaves until Tor carries everything, the proxy waits.",
                    "Incognito demandé : rien de nouveau ne part avant que Tor ne transporte tout, le proxy attend.",
                )
                .to_owned(),
            );
        }
        status_text(&self.proxy.status, lang)
    }

    #[must_use]
    pub fn proxy_notice(&self) -> Option<&'static str> {
        let lang = self.lang;
        self.proxy.notice.map(|notice| match notice {
            ProxyNotice::Socks5h => lang.pick(
                "socks5:// became socks5h://: names are resolved by the proxy, never on this device.",
                "socks5:// devient socks5h:// : les noms sont résolus par le proxy, jamais sur cet appareil.",
            ),
            ProxyNotice::Split => lang.pick(
                "User and password moved to their own fields.",
                "Utilisateur et mot de passe placés dans leurs champs.",
            ),
        })
    }
}

fn status_text(status: &ProxyStatus, lang: Lang) -> Option<String> {
    Some(match status {
        ProxyStatus::Idle => return None,
        ProxyStatus::Testing => lang.pick("Testing...", "Test en cours...").to_owned(),
        ProxyStatus::Reached(elapsed) => format!(
            "{} {} ms.",
            lang.pick(
                "The proxy answers: catalog signature received in",
                "Le proxy répond : signature du catalogue reçue en",
            ),
            elapsed.as_millis()
        ),
        ProxyStatus::Failed(error) => format!(
            "{} {error}",
            lang.pick(
                "No answer through this proxy:",
                "Aucune réponse par ce proxy :"
            )
        ),
        ProxyStatus::Saving => lang.pick("Saving...", "Enregistrement...").to_owned(),
        ProxyStatus::Saved => lang
            .pick(
                "Saved: every connection goes through this proxy, at each start too.",
                "Enregistré : chaque connexion passe par ce proxy, à chaque démarrage aussi.",
            )
            .to_owned(),
        ProxyStatus::Paused => lang
            .pick(
                "Paused: connections are direct, the address is kept.",
                "En pause : connexions directes, adresse gardée.",
            )
            .to_owned(),
        ProxyStatus::Resumed => lang
            .pick(
                "Resumed: every connection goes through this proxy again.",
                "Repris : chaque connexion passe de nouveau par ce proxy.",
            )
            .to_owned(),
        ProxyStatus::Removed => lang
            .pick(
                "Removed: connections are direct.",
                "Retiré : connexions directes.",
            )
            .to_owned(),
        ProxyStatus::Refused(error) => error.clone(),
    })
}
