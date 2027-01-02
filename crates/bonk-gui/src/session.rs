// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bonk_net::Leaving;

use crate::exits::Exits;

const INCOGNITO: &str = "--session-incognito=";

#[derive(Debug, Clone, Default)]
pub(crate) struct Session {
    incognito: Arc<AtomicBool>,
    pub(crate) exits: Exits,
}

impl Session {
    pub(crate) fn begin(handed_over: Option<bool>, incognito_at_start: bool) -> Self {
        let session = Self::default();
        session.keep(handed_over.unwrap_or(incognito_at_start));
        session
    }

    pub(crate) fn incognito(&self) -> bool {
        self.incognito.load(Ordering::Relaxed)
    }

    pub(crate) fn keep(&self, incognito: bool) {
        self.incognito.store(incognito, Ordering::Relaxed);
    }

    pub(crate) fn stop_reads(&self) {
        self.exits.stop(Leaving::ThroughTor);
    }

    pub(crate) fn restart(&self, program: &Path) -> Command {
        self.stop_reads();
        let mut command = Command::new(program);
        command.args(self.arguments(std::env::args_os().skip(1)));
        command
    }

    fn arguments(&self, own: impl Iterator<Item = OsString>) -> Vec<OsString> {
        own.filter(|argument| {
            !argument
                .as_encoded_bytes()
                .starts_with(INCOGNITO.as_bytes())
        })
        .chain([format!("{INCOGNITO}{}", self.incognito()).into()])
        .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn hands_over(command: &Command, incognito: bool) -> bool {
        let expected = format!("{INCOGNITO}{incognito}");
        command.get_args().last() == Some(expected.as_ref()) && command.get_envs().all(unrelated)
    }

    fn unrelated((name, _): (&std::ffi::OsStr, Option<&std::ffi::OsStr>)) -> bool {
        !name.to_string_lossy().contains("INCOGNITO")
    }

    #[test]
    fn a_first_start_follows_the_setting_and_a_restart_the_session() {
        for setting in [true, false] {
            assert_eq!(Session::begin(None, setting).incognito(), setting);
            for session in [true, false] {
                assert_eq!(Session::begin(Some(session), setting).incognito(), session);
            }
        }
    }

    #[test]
    fn a_second_restart_replaces_the_state_of_the_first() {
        let own = ["gui", "--session-incognito=true", "--image", "debian-13"];
        let arguments =
            Session::begin(Some(false), true).arguments(own.map(Into::into).into_iter());
        assert_eq!(
            arguments,
            ["gui", "--image", "debian-13", "--session-incognito=false"]
        );
    }
}
