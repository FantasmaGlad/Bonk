// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Duration;

use bonk_net::{ProxyAddress, ProxyError, ProxySetting, Secret};

use crate::model::{Effect, Effects, Focus, Model};

mod buttons;
#[cfg(test)]
mod tests;
mod text;

pub use buttons::ProxyButton;
pub use text::ProxyLabels;

#[derive(Debug, Default)]
pub struct ProxyForm {
    pub saved: ProxySetting,
    pub address: String,
    pub user: String,
    pub password: Secret,
    pub notice: Option<ProxyNotice>,
    pub status: ProxyStatus,
    pub confirm_remove: bool,
    pending: Option<ProxySetting>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyNotice {
    Socks5h,
    Split,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ProxyStatus {
    #[default]
    Idle,
    Testing,
    Reached(Duration),
    Failed(String),
    Saving,
    Saved,
    Paused,
    Resumed,
    Removed,
    Refused(String),
}

#[derive(Debug, Clone)]
pub enum ProxyMessage {
    Address(String),
    User(String),
    Password(Secret),
    Test,
    Tested(Result<Duration, String>),
    Stopped,
    Save,
    Saved(Result<(), String>),
    TogglePause,
    Remove,
    ConfirmRemove,
    CancelRemove,
}

impl ProxyForm {
    fn busy(&self) -> bool {
        matches!(self.status, ProxyStatus::Testing | ProxyStatus::Saving)
    }

    pub(crate) fn testing(&self) -> bool {
        self.status == ProxyStatus::Testing
    }

    fn draft(&self) -> Option<Result<ProxyAddress, ProxyError>> {
        (!self.address.trim().is_empty())
            .then(|| ProxyAddress::with_login(&self.address, &self.user, &self.password))
    }

    fn clear(&mut self) {
        self.address.clear();
        self.user.clear();
        self.password = Secret::default();
        self.notice = None;
        self.confirm_remove = false;
    }

    fn type_address(&mut self, text: String) {
        self.notice = None;
        let text = match bonk_net::socks5h_instead(&text) {
            Some(fixed) => {
                self.notice = Some(ProxyNotice::Socks5h);
                fixed
            }
            None => text,
        };
        let fields = ProxyAddress::parse(&text)
            .ok()
            .and_then(|address| address.login_fields())
            .filter(|(_, user, _)| !user.is_empty());
        match fields {
            Some((bare, user, password)) if self.user.is_empty() && self.password.is_empty() => {
                self.address = bare;
                self.user = user;
                self.password = password;
                self.notice = self.notice.or(Some(ProxyNotice::Split));
            }
            _ => self.address = text,
        }
    }
}

impl Model {
    #[must_use]
    pub fn proxy_editable(&self) -> bool {
        !matches!(self.proxy.saved, ProxySetting::Variable(_)) && !self.proxy.busy()
    }

    #[must_use]
    pub fn proxy_testable(&self) -> bool {
        let something = self.proxy.draft().is_some() || self.proxy.saved.address().is_some();
        let something = something || matches!(self.proxy.saved, ProxySetting::Paused(_));
        !self.offline && !self.use_tor && !self.proxy.busy() && something
    }

    #[must_use]
    pub fn proxy_removable(&self) -> bool {
        self.proxy_editable()
            && matches!(
                self.proxy.saved,
                ProxySetting::Saved(_) | ProxySetting::Paused(_) | ProxySetting::Unusable(_)
            )
    }

    #[must_use]
    pub fn proxy_pause_switch(&self) -> Option<bool> {
        if !self.proxy_editable() {
            return None;
        }
        match self.proxy.saved {
            ProxySetting::Saved(_) => Some(true),
            ProxySetting::Paused(_) => Some(false),
            _ => None,
        }
    }

    pub fn apply_proxy(&mut self, message: ProxyMessage) -> Effects {
        match message {
            ProxyMessage::Address(text) if self.proxy_editable() => {
                self.edited(Focus::ProxyAddress, |form| form.type_address(text))
            }
            ProxyMessage::User(text) if self.proxy_editable() => {
                self.edited(Focus::ProxyUser, |form| form.user = text)
            }
            ProxyMessage::Password(secret) if self.proxy_editable() => {
                self.edited(Focus::ProxyPassword, |form| form.password = secret)
            }
            ProxyMessage::Test => self.test_proxy(),
            ProxyMessage::Tested(Err(_)) if self.to_stop().is_some() => {
                self.test_ended(ProxyStatus::Idle)
            }
            ProxyMessage::Stopped => self.test_ended(ProxyStatus::Idle),
            ProxyMessage::Tested(Ok(elapsed)) => self.test_ended(ProxyStatus::Reached(elapsed)),
            ProxyMessage::Tested(Err(error)) => self.test_ended(ProxyStatus::Failed(error)),
            ProxyMessage::Save => self.save_proxy(),
            ProxyMessage::Saved(result) => self.proxy_saved(result),
            ProxyMessage::TogglePause => self.toggle_pause(),
            ProxyMessage::Remove => {
                self.proxy.confirm_remove = self.proxy_removable();
                self.focus = Some(if self.proxy.confirm_remove {
                    Focus::ProxyKeep
                } else {
                    Focus::ProxyRemove
                });
                Vec::new()
            }
            ProxyMessage::ConfirmRemove if self.proxy.confirm_remove && self.proxy_removable() => {
                self.focus = Some(Focus::ProxySave);
                self.proxy.confirm_remove = false;
                self.proxy.pending = Some(ProxySetting::None);
                self.proxy.status = ProxyStatus::Saving;
                vec![Effect::SaveProxy(None)]
            }
            ProxyMessage::CancelRemove => {
                self.focus = Some(Focus::ProxyRemove);
                self.proxy.confirm_remove = false;
                Vec::new()
            }
            ProxyMessage::Address(_)
            | ProxyMessage::User(_)
            | ProxyMessage::Password(_)
            | ProxyMessage::ConfirmRemove => Vec::new(),
        }
    }

    fn test_ended(&mut self, status: ProxyStatus) -> Effects {
        if !self.proxy.testing() {
            return Vec::new();
        }
        let announced = self.incognito();
        self.proxy.status = status;
        self.once_incognito(announced)
    }

    fn edited(&mut self, field: Focus, edit: impl FnOnce(&mut ProxyForm)) -> Effects {
        self.focus = Some(field);
        edit(&mut self.proxy);
        self.proxy.status = ProxyStatus::Idle;
        self.proxy.confirm_remove = false;
        Vec::new()
    }

    fn test_proxy(&mut self) -> Effects {
        self.focus = Some(Focus::ProxyTest);
        if !self.proxy_testable() {
            return Vec::new();
        }
        let route = match self.proxy.draft() {
            Some(Ok(address)) => Some(address.secret_url()),
            Some(Err(error)) => {
                self.proxy.status = ProxyStatus::Refused(error.to_string());
                return Vec::new();
            }
            None => match &self.proxy.saved {
                ProxySetting::Paused(address) => Some(address.secret_url()),
                _ => None,
            },
        };
        self.proxy.status = ProxyStatus::Testing;
        vec![Effect::TestProxy(route)]
    }

    fn save_proxy(&mut self) -> Effects {
        self.focus = Some(Focus::ProxySave);
        if !self.proxy_editable() {
            return Vec::new();
        }
        match self.proxy.draft() {
            None => Vec::new(),
            Some(Err(error)) => {
                self.proxy.status = ProxyStatus::Refused(error.to_string());
                Vec::new()
            }
            Some(Ok(address)) => {
                let url = address.secret_url();
                self.proxy.pending = Some(ProxySetting::Saved(address));
                self.proxy.status = ProxyStatus::Saving;
                vec![Effect::SaveProxy(Some(url))]
            }
        }
    }

    fn toggle_pause(&mut self) -> Effects {
        self.focus = Some(Focus::ProxyPause);
        let (Some(pause), Some(address)) = (self.proxy_pause_switch(), self.kept_address()) else {
            return Vec::new();
        };
        self.proxy.pending = Some(if pause {
            ProxySetting::Paused(address)
        } else {
            ProxySetting::Saved(address)
        });
        self.proxy.status = ProxyStatus::Saving;
        vec![Effect::PauseProxy(pause)]
    }

    fn kept_address(&self) -> Option<ProxyAddress> {
        match &self.proxy.saved {
            ProxySetting::Saved(address) | ProxySetting::Paused(address) => Some(address.clone()),
            _ => None,
        }
    }

    fn proxy_saved(&mut self, result: Result<(), String>) -> Effects {
        let pending = self.proxy.pending.take();
        match (result, pending) {
            (Ok(()), Some(setting)) => {
                self.proxy.status = match (&self.proxy.saved, &setting) {
                    (_, ProxySetting::None) => ProxyStatus::Removed,
                    (_, ProxySetting::Paused(_)) => ProxyStatus::Paused,
                    (ProxySetting::Paused(before), ProxySetting::Saved(after))
                        if before == after =>
                    {
                        ProxyStatus::Resumed
                    }
                    _ => ProxyStatus::Saved,
                };
                self.proxy.saved = setting;
                self.proxy.clear();
                self.reload_catalog()
            }
            (Ok(()), None) => Vec::new(),
            (Err(error), _) => {
                self.proxy.status = ProxyStatus::Refused(error);
                Vec::new()
            }
        }
    }
}
