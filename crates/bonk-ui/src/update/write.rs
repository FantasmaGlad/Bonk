// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::{Duration, Instant};

use bonk_core::format::table::TableKind;
use bonk_core::write::Phase;

use crate::burn::burn_args;
use crate::event::{Event, write_args};
use crate::model::{Effect, Effects, Focus, Message, Model, WRITE_DELAY, WriteState};

impl Model {
    pub(super) fn apply_write(&mut self, message: Message) -> Effects {
        match message {
            Message::StartWrite => return self.start_write(false),
            Message::ConfirmInternal => {
                self.confirming_internal = false;
                return self.start_write(true);
            }
            Message::CloseInternal => {
                self.confirming_internal = false;
                self.focus = Some(Focus::Action);
            }
            Message::CancelWrite => {
                self.focus = Some(Focus::Action);
                if let WriteState::Running { pid: Some(pid), .. } = &self.write {
                    log::info!(target: "bonk::gui", pid = *pid; "cancelling the write");
                    return vec![Effect::CancelWrite(*pid)];
                }
            }
            Message::DismissWrite => {
                self.write = WriteState::Idle;
                self.selected = None;
                self.requested = None;
                self.browse.anyway = None;
                self.fix_focus();
            }
            Message::Write(event) => self.on_write_event(event),
            Message::Clock => return self.inspect_draft(),
            Message::Inspected(image, report) => self.on_inspected(&image, report.as_ref()),
            _ => {}
        }
        Vec::new()
    }

    pub fn sync_write(&mut self) {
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
            (_, None) => self.write = WriteState::Idle,
        }
    }

    #[must_use]
    pub fn refuses_address(&self, image: &str) -> bool {
        let image = image.trim().to_ascii_lowercase();
        self.network_closed()
            && ["http://", "https://", "ftp://"]
                .iter()
                .any(|scheme| image.starts_with(scheme))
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

    #[must_use]
    pub fn write_ready(&self, image: &str, elapsed: Duration) -> bool {
        !image.trim().is_empty()
            && elapsed >= WRITE_DELAY
            && !self.refuses_draft()
            && !self.vault.is_busy()
    }

    pub fn start_write(&mut self, internal_confirmed: bool) -> Effects {
        self.focus = Some(Focus::Action);
        let WriteState::Draft {
            disk_id,
            image,
            hash,
            raw,
            mbr,
            chosen,
        } = &self.write
        else {
            return Vec::new();
        };
        if !self.write_ready(image, chosen.elapsed()) || !self.is_target(disk_id) {
            return Vec::new();
        }
        let args = if self.burns(disk_id) {
            let view = self.burn_view(image, hash);
            let Some(view) = view.filter(|_| self.burn_refusal(image, hash).is_none()) else {
                return Vec::new();
            };
            burn_args(disk_id, view, self.proxy())
        } else {
            if self.is_internal(disk_id) && !internal_confirmed {
                self.confirming_internal = true;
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

    pub fn on_write_event(&mut self, event: Event) {
        match (event, &mut self.write) {
            (Event::Started(new), WriteState::Running { pid, .. }) => *pid = Some(new),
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
            }
            (Event::Finished(outcome), WriteState::Running { disk_id, .. }) => {
                log::info!(target: "bonk::gui", outcome = format!("{outcome:?}").as_str(); "write finished");
                self.write = WriteState::Finished {
                    disk_id: disk_id.clone(),
                    outcome,
                };
                self.fix_focus();
            }
            _ => {}
        }
    }
}
