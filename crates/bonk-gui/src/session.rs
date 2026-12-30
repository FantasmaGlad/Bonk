// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::ffi::OsString;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const INCOGNITO: &str = "BONK_SESSION_INCOGNITO";

#[derive(Debug, Clone, Default)]
pub(crate) struct Session(Arc<AtomicBool>);

impl Session {
    pub(crate) fn begin(incognito_at_start: bool, var: impl Fn(&str) -> Option<OsString>) -> Self {
        let handed_over = match var(INCOGNITO).as_ref().and_then(|value| value.to_str()) {
            Some("true") => Some(true),
            Some("false") => Some(false),
            _ => None,
        };
        let session = Self::default();
        session.keep(handed_over.unwrap_or(incognito_at_start));
        session
    }

    pub(crate) fn incognito(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn keep(&self, incognito: bool) {
        self.0.store(incognito, Ordering::Relaxed);
    }

    pub(crate) fn hand_over(&self, command: &mut Command) {
        command.env(INCOGNITO, self.incognito().to_string());
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn received_by(command: &Command, incognito_at_start: bool) -> bool {
        Session::begin(incognito_at_start, |name| {
            command
                .get_envs()
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value.map(OsString::from))
        })
        .incognito()
    }

    #[test]
    fn a_first_start_follows_the_setting() {
        let nothing = |_: &str| None;
        assert!(Session::begin(true, nothing).incognito());
        assert!(!Session::begin(false, nothing).incognito());
        let unreadable = |_: &str| Some(OsString::from("maybe"));
        assert!(Session::begin(true, unreadable).incognito());
    }

    #[test]
    fn a_restart_receives_the_state_whatever_the_setting() {
        for incognito in [true, false] {
            let session = Session::default();
            session.keep(incognito);
            let mut command = Command::new("bonk");
            session.hand_over(&mut command);
            for at_start in [true, false] {
                assert_eq!(received_by(&command, at_start), incognito);
            }
        }
    }
}
