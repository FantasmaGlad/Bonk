// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;

use crate::command::tor_args;
use crate::event::{Event, Outcome};
use crate::model::{Effect, Effects, Model};
use crate::stop::Job;
use crate::writing::CANCELLED;

#[derive(Debug, Clone, PartialEq)]
pub enum DownloadState {
    Running {
        id: String,
        pid: Option<u32>,
        step: Option<Step>,
    },
    Finished {
        id: String,
        outcome: Outcome,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub phase: Phase,
    pub done: u64,
    pub total: Option<u64>,
    pub rate: f64,
}

impl DownloadState {
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Running { id, .. } | Self::Finished { id, .. } => id,
        }
    }

    #[must_use]
    pub fn running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }
}

#[must_use]
pub fn download_args(id: &str, tor: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = ["catalog", "download", id, "--progress", "json"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    args.extend(tor_args(tor));
    args
}

impl Model {
    #[must_use]
    pub fn downloading(&self) -> bool {
        self.browse
            .download
            .as_ref()
            .is_some_and(DownloadState::running)
    }

    pub(super) fn start_download(&mut self, id: String) -> Effects {
        let downloadable = self.opened_system().is_some_and(|system| {
            system
                .choices
                .iter()
                .any(|choice| choice.id == id && choice.downloads())
        });
        if !downloadable || self.download_hold().is_some() {
            return Vec::new();
        }
        let args = download_args(&id, self.proxy());
        log::info!(target: "bonk::gui", image = id.as_str(); "downloading without writing");
        self.last_job = Some(Job::Download);
        self.browse.download = Some(DownloadState::Running {
            id,
            pid: None,
            step: None,
        });
        vec![Effect::RunDownload(args)]
    }

    pub(super) fn download_event(&mut self, event: Event) -> Effects {
        let stopped = self.stopping(Job::Download);
        let Some(DownloadState::Running { id, pid, step }) = &mut self.browse.download else {
            return Vec::new();
        };
        match event {
            Event::Started(started) => {
                *pid = Some(started);
                return self.process_known(Job::Download);
            }
            Event::Progress {
                phase,
                done,
                total,
                rate,
                ..
            } => {
                *step = Some(Step {
                    phase,
                    done,
                    total,
                    rate,
                });
            }
            Event::Finished(outcome) => {
                let outcome = match outcome {
                    Outcome::Failed { message, .. } if stopped => Outcome::Failed {
                        code: Some(CANCELLED.to_owned()),
                        message,
                    },
                    outcome => outcome,
                };
                let kept = matches!(outcome, Outcome::Downloaded { .. });
                self.browse.download = Some(DownloadState::Finished {
                    id: id.clone(),
                    outcome,
                });
                self.ended(Job::Download);
                return if kept {
                    vec![Effect::ListKept]
                } else {
                    Vec::new()
                };
            }
        }
        Vec::new()
    }
}
