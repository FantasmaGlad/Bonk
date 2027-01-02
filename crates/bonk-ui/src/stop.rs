// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use crate::browse::DownloadState;
use crate::model::{Effect, Effects, Model, WriteState};
use crate::vault::VaultState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Write,
    Vault,
    Download,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stop {
    job: Job,
    sent: bool,
}

impl Model {
    fn process_of(&self, job: Job) -> Option<Option<u32>> {
        match job {
            Job::Write => match &self.write {
                WriteState::Running { pid, .. } => Some(*pid),
                _ => None,
            },
            Job::Vault => match &self.vault {
                VaultState::Busy { pid, .. } => Some(*pid),
                _ => None,
            },
            Job::Download => match &self.browse.download {
                Some(DownloadState::Running { pid, .. }) => Some(*pid),
                _ => None,
            },
        }
    }

    #[must_use]
    pub fn stopping(&self, job: Job) -> bool {
        self.stops.iter().any(|stop| stop.job == job)
    }

    pub(crate) fn stop_sent_to(&self, job: Job) -> bool {
        self.stops.contains(&Stop { job, sent: true })
    }

    pub(crate) fn stop(&mut self, job: Job) -> Effects {
        let Some(process) = self.process_of(job).filter(|_| !self.stopping(job)) else {
            return Vec::new();
        };
        log::info!(target: "bonk::gui", "stop asked: {job:?}");
        self.stops.push(Stop { job, sent: false });
        process.map(Effect::CancelWrite).into_iter().collect()
    }

    pub(crate) fn process_known(&self, job: Job) -> Effects {
        let asked = self
            .process_of(job)
            .flatten()
            .filter(|_| self.stopping(job));
        asked.map(Effect::CancelWrite).into_iter().collect()
    }

    pub(crate) fn stop_sent(&mut self, process: u32) {
        for at in 0..self.stops.len() {
            let job = self.stops[at].job;
            self.stops[at].sent |= self.process_of(job) == Some(Some(process));
        }
    }

    pub(crate) fn ended(&mut self, job: Job) {
        self.stops.retain(|stop| stop.job != job);
    }

    pub(crate) fn burning(&self) -> bool {
        matches!(self.write, WriteState::Running { .. }) && self.writing.burning()
    }

    #[must_use]
    pub fn may_stop(&self, job: Job) -> bool {
        !self.stopping(job) && !(job == Job::Write && self.burning())
    }

    pub(crate) fn burn_note(&self) -> &'static str {
        if self.writing.test {
            self.lang.pick(
                "This is a test burn: nothing is burned on the disc. It is not interrupted: Bonk stops when it ends.",
                "C'est une gravure d'essai : rien n'est gravé sur le disque. Elle ne s'interrompt pas : Bonk s'arrête à la fin.",
            )
        } else {
            self.lang.pick(
                "This disc is being burned: it is not interrupted. Bonk stops when it ends.",
                "Ce disque est en cours de gravure : elle ne s'interrompt pas. Bonk s'arrête à la fin.",
            )
        }
    }

    #[must_use]
    pub fn cancel_label(&self, job: Job) -> &'static str {
        if self.stopping(job) {
            self.lang.pick("Stopping...", "Arrêt en cours...")
        } else {
            self.lang.pick("Cancel", "Annuler")
        }
    }

    #[must_use]
    pub fn plugged_note(&self, job: Job) -> &'static str {
        if job == Job::Write && self.burning() {
            self.burn_note()
        } else if self.stopping(job) {
            self.lang.pick(
                "Keep the drive plugged in until the result.",
                "Laissez le disque branché jusqu'au résultat.",
            )
        } else {
            self.lang.pick(
                "Do not unplug it before the result.",
                "Ne le débranchez pas avant le résultat.",
            )
        }
    }
}
