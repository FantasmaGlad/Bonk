// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::Instant;

use bonk_core::format::table::TableKind;
use bonk_core::write::Phase;

use crate::burn::burn_args;
use crate::event::{Event, write_args};
use crate::hold::is_web_address;
use crate::model::{Effect, Effects, Focus, Message, Model, WriteState};
use crate::stop::Job;

impl Model {
    pub(super) fn apply_write(&mut self, message: Message) -> Effects {
        match message {
            Message::StartWrite => return self.start_write(false),
            Message::ConfirmInternal if self.confirming_internal && self.write_ready() => {
                self.confirming_internal = false;
                return self.start_write(true);
            }
            Message::CloseInternal => {
                self.confirming_internal = false;
                self.focus = Some(Focus::Action);
            }
            Message::CancelWrite => {
                self.focus = Some(Focus::Action);
                return self.stop(Job::Write);
            }
            Message::StopSent(process) => self.stop_sent(process),
            Message::DismissWrite => {
                self.write = WriteState::Idle;
                self.selected = None;
                self.requested = None;
                self.browse.anyway = None;
                self.follow_selection();
                self.fix_focus();
            }
            Message::Write(event) => return self.on_write_event(event),
            Message::Clock => return self.inspect_draft(),
            Message::Inspected(image, report) => self.on_inspected(&image, report.as_ref()),
            _ => {}
        }
        Vec::new()
    }

    pub fn sync_write(&mut self) {
        self.follow_selection();
        if matches!(
            self.write,
            WriteState::Running { .. } | WriteState::Finished { .. }
        ) {
            return;
        }
        let wanted = self.selected.clone().filter(|id| self.is_target(id));
        match (&self.write, wanted) {
            (current, Some(id)) if current.disk_id() == Some(id.as_str()) => {}
            (_, Some(id)) => {
                self.confirming_internal = false;
                self.write = WriteState::Draft {
                    disk_id: id,
                    image: String::new(),
                    hash: String::new(),
                    raw: false,
                    mbr: TableKind::WINDOWS_DEFAULT == TableKind::Mbr,
                    chosen: Instant::now(),
                };
                self.burn.reset_options();
                self.fill_requested();
                if let Some(kept) = self.library.chosen.take() {
                    self.fill_draft(&kept);
                    self.requested = None;
                }
            }
            (_, None) => {
                self.confirming_internal = false;
                self.write = WriteState::Idle;
            }
        }
    }

    #[must_use]
    pub fn refuses_address(&self, image: &str) -> bool {
        self.network_closed() && is_web_address(image)
    }

    #[must_use]
    pub fn refuses_draft(&self) -> bool {
        matches!(&self.write, WriteState::Draft { image, hash, .. }
            if self.refuses_address(image) || self.refuses_address(hash))
    }

    #[must_use]
    pub fn address_refusal(&self) -> &'static str {
        if self.offline {
            self.lang.pick(
                "Offline mode: a web address is not downloaded.",
                "Mode hors ligne : une adresse web n'est pas téléchargée.",
            )
        } else if self.closing_outside_tor() {
            self.lang.pick(
                "Incognito is starting: a web address is downloaded only through Tor.",
                "L'incognito démarre : une adresse web ne se télécharge que par Tor.",
            )
        } else {
            self.lang.pick(
                "Waiting for Tor: a web address is downloaded only through it.",
                "En attente de Tor : une adresse web ne se télécharge que par lui.",
            )
        }
    }

    pub fn start_write(&mut self, internal_confirmed: bool) -> Effects {
        self.focus = Some(Focus::Action);
        let WriteState::Draft {
            disk_id,
            image,
            hash,
            raw,
            mbr,
            ..
        } = &self.write
        else {
            return Vec::new();
        };
        if !self.write_ready() || !self.is_target(disk_id) {
            return Vec::new();
        }
        let args = if self.burns(disk_id) {
            let Some(view) = self.burn_view(image, hash) else {
                return Vec::new();
            };
            burn_args(disk_id, view, self.proxy())
        } else {
            if self.is_internal(disk_id) && !internal_confirmed {
                self.confirming_internal = true;
                self.focus = Some(Focus::GiveUp);
                self.restart_delay();
                return Vec::new();
            }
            write_args(
                disk_id,
                self.write_view(image, hash, *raw, *mbr, internal_confirmed),
                self.view_options(),
                self.proxy(),
            )
        };
        log::info!(target: "bonk::gui", disk = disk_id.as_str(); "starting the write");
        self.writing = self.describe_write(disk_id, image);
        self.last_job = Some(Job::Write);
        self.write_fetches = is_web_address(image) || is_web_address(hash);
        self.write = WriteState::Running {
            disk_id: disk_id.clone(),
            pid: None,
            phase: Phase::Write,
            done: 0,
            total: None,
            rate: 0.0,
            copy: None,
        };
        vec![Effect::StartWrite(args)]
    }

    pub fn on_write_event(&mut self, event: Event) -> Effects {
        let unheard = self.stopping(Job::Write) && self.writing.last_seen().is_none();
        match (event, &mut self.write) {
            (Event::Started(new), WriteState::Running { pid, .. }) => {
                *pid = Some(new);
                self.writing.start();
                return self.process_known(Job::Write);
            }
            (
                Event::Progress {
                    phase: p,
                    done: d,
                    total: t,
                    rate: r,
                    copy: c,
                },
                WriteState::Running {
                    phase,
                    done,
                    total,
                    rate,
                    copy,
                    ..
                },
            ) => {
                (*phase, *done, *total, *rate, *copy) = (p, d, t, r, c);
                self.write_fetches &= p == Phase::Download;
                self.writing.see(p);
            }
            (Event::Finished(outcome), WriteState::Running { disk_id, .. }) => {
                log::info!(target: "bonk::gui", outcome = format!("{outcome:?}").as_str(); "write finished");
                let outcome = if unheard && outcome.killed() {
                    outcome.stopped()
                } else {
                    outcome
                };
                self.write = WriteState::Finished {
                    disk_id: disk_id.clone(),
                    outcome,
                };
                self.ended(Job::Write);
                self.last_job = Some(Job::Write);
                self.fix_focus();
            }
            _ => {}
        }
        Vec::new()
    }
}
