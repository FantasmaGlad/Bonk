// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;
use bonk_hal::notify::{Notice, Step};

use crate::browse::DownloadState;
use crate::event::{Outcome, VaultDone};
use crate::model::{Model, WriteState};
use crate::stop::Job;
use crate::vault::VaultState;
use crate::writing::CANCELLED;

impl Model {
    #[must_use]
    pub fn notice(&self) -> Option<Notice> {
        self.notice_of(self.last_job?)
    }

    #[must_use]
    pub fn notice_of(&self, job: Job) -> Option<Notice> {
        if !self.notify {
            return None;
        }
        let step = match job {
            Job::Write => self.write_step(),
            Job::Vault => self.vault_step_shown(),
            Job::Download => self.download_step(),
        }?;
        Some(Notice::new(&step, self.lang))
    }

    fn write_step(&self) -> Option<Step> {
        match &self.write {
            WriteState::Running {
                phase, done, total, ..
            } => Some(progress(*phase, *done, *total)),
            WriteState::Finished { outcome, .. } => ended(outcome),
            _ => None,
        }
    }

    fn vault_step_shown(&self) -> Option<Step> {
        match &self.vault {
            VaultState::Busy {
                phase: Some(phase),
                done,
                total,
                ..
            } => Some(progress(*phase, *done, *total)),
            VaultState::Finished { outcome, .. } => ended(outcome),
            _ => None,
        }
    }

    fn download_step(&self) -> Option<Step> {
        match self.browse.download.as_ref()? {
            DownloadState::Running { step, .. } => {
                step.map(|step| progress(step.phase, step.done, step.total))
            }
            DownloadState::Finished { outcome, .. } => ended(outcome),
        }
    }
}

fn progress(phase: Phase, done: u64, total: Option<u64>) -> Step {
    Step::Progress { phase, done, total }
}

fn ended(outcome: &Outcome) -> Option<Step> {
    Some(match outcome {
        Outcome::Done { verified, .. } => Step::Written {
            verified: *verified,
        },
        Outcome::Burned(done) if done.test => return None,
        Outcome::Burned(done) => Step::Burned {
            verified: done.verified,
        },
        Outcome::Downloaded { path, .. } => Step::Downloaded { path: path.clone() },
        Outcome::Failed {
            code: Some(code), ..
        } if code == CANCELLED => Step::Cancelled,
        Outcome::Failed { message, .. } => Step::Failed {
            message: message.clone(),
        },
        Outcome::Vault(VaultDone::Prepared) => Step::VaultReady,
        Outcome::Vault(VaultDone::Added { name, .. }) => Step::VaultAdded { name: name.clone() },
        Outcome::Vault(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use bonk_hal::Lang;

    use super::*;
    use crate::browse::BrowseMessage;
    use crate::catalog::CatalogState;
    use crate::command::ViewOptions;
    use crate::event::Event;
    use crate::model::Message;

    fn model(notify: bool) -> Model {
        let options = ViewOptions {
            notify,
            ..ViewOptions::default()
        };
        Model::new(options, Lang::Fr).0
    }

    fn running(phase: Phase, done: u64) -> WriteState {
        WriteState::Running {
            disk_id: "usb-a".to_owned(),
            pid: None,
            phase,
            done,
            total: Some(100),
            rate: 0.0,
            copy: None,
        }
    }

    #[test]
    fn each_write_step_gives_its_notification() {
        let mut model = model(true);
        assert_eq!(model.notice_of(Job::Write), None, "nothing runs");
        for (phase, title) in [
            (Phase::Download, "Téléchargement"),
            (Phase::Source, "Contrôle de l'image"),
            (Phase::Write, "Écriture"),
            (Phase::Verify, "Vérification"),
        ] {
            model.write = running(phase, 40);
            let notice = model.notice_of(Job::Write);
            assert_eq!(
                notice.as_ref().map(|n| (n.title.as_str(), n.percent)),
                Some((title, Some(40)))
            );
        }
    }

    #[test]
    fn end_failure_and_cancel() {
        let mut model = model(true);
        let finished = |outcome| WriteState::Finished {
            disk_id: "usb-a".to_owned(),
            outcome,
        };
        model.write = finished(Outcome::Done {
            bytes: 1,
            verified: true,
            cache_kept: false,
            gpt_repaired: false,
            secure_boot: None,
            bios_boot: false,
            boots: false,
        });
        assert_eq!(
            model.notice_of(Job::Write).map(|n| n.title),
            Some("Clé prête".to_owned())
        );
        model.write = finished(Outcome::Failed {
            code: Some(CANCELLED.to_owned()),
            message: "cancelled".to_owned(),
        });
        assert_eq!(
            model.notice_of(Job::Write).map(|n| n.title),
            Some("Annulé".to_owned())
        );
        model.write = finished(Outcome::Failed {
            code: Some("E4002".to_owned()),
            message: "mismatch".to_owned(),
        });
        assert_eq!(
            model.notice_of(Job::Write).map(|n| (n.title, n.body)),
            Some(("Échec".to_owned(), "mismatch".to_owned()))
        );
    }

    #[test]
    fn an_old_result_never_announces_the_end_of_another_work() {
        let mut model = model(true);
        model.write = running(Phase::Write, 10);
        let _ = model.update(Message::Write(Event::Finished(Outcome::Done {
            bytes: 1,
            verified: true,
            cache_kept: false,
            gpt_repaired: false,
            secure_boot: None,
            bios_boot: false,
            boots: false,
        })));
        model.catalog = CatalogState::Ready(vec![crate::browse::tests::debian()]);
        model.browse.opened = Some("Debian".to_owned());
        let _ = model.update(Message::Browse(BrowseMessage::Download(
            "debian-live".to_owned(),
        )));
        assert!(model.downloading());
        let failed = Event::Finished(Outcome::Failed {
            code: Some("E3009".to_owned()),
            message: "cut".to_owned(),
        });
        let _ = model.update(Message::Browse(BrowseMessage::DownloadEvent(failed)));
        assert_eq!(model.notice().map(|n| n.title), Some("Échec".to_owned()));
    }

    #[test]
    fn the_end_of_a_write_is_announced_under_a_download() {
        let mut model = model(true);
        model.write = running(Phase::Write, 10);
        model.browse.download = Some(DownloadState::Running {
            id: "debian-live".to_owned(),
            pid: None,
            step: None,
        });
        model.last_job = Some(Job::Download);
        let ended = |model: &mut Model, outcome| {
            let _ = model.update(Message::Write(Event::Finished(outcome)));
            model.notice().map(|notice| notice.title)
        };
        let failed = Outcome::Failed {
            code: Some("E4001".to_owned()),
            message: "unplugged".to_owned(),
        };
        assert_eq!(ended(&mut model, failed), Some("Échec".to_owned()));
        let step = Event::Progress {
            phase: Phase::Download,
            done: 1,
            total: Some(2),
            rate: 1.0,
            copy: None,
        };
        let _ = model.update(Message::Browse(BrowseMessage::DownloadEvent(step)));
        assert_eq!(
            model.notice().map(|notice| notice.title),
            Some("Échec".to_owned()),
            "not hidden by the download"
        );
        let saved = Event::Finished(Outcome::Downloaded {
            path: "/x.iso".to_owned(),
            bytes: 1,
        });
        let _ = model.update(Message::Browse(BrowseMessage::DownloadEvent(saved)));
        assert!(model.notice().is_some_and(|notice| notice.last));
        assert_ne!(
            model.notice().map(|notice| notice.title),
            Some("Échec".to_owned())
        );
    }

    #[test]
    fn a_vault_announces_its_end_by_its_name() {
        let mut model = model(true);
        let _ = model.run_vault("usb-a".to_owned(), crate::vault::VaultAction::Add, None);
        let added = Event::Finished(Outcome::Vault(VaultDone::Added {
            name: "arch.iso".to_owned(),
            bytes: 1,
        }));
        let _ = model.update(Message::Vault(crate::vault::VaultMessage::Event(added)));
        let notice = model.notice().map(|notice| (notice.title, notice.body));
        let expected = Notice::new(
            &Step::VaultAdded {
                name: "arch.iso".to_owned(),
            },
            Lang::Fr,
        );
        assert_eq!(notice, Some((expected.title, expected.body)));
    }

    #[test]
    fn a_vault_only_listed_announces_nothing() {
        let mut model = model(true);
        let _ = model.run_vault("usb-a".to_owned(), crate::vault::VaultAction::List, None);
        let failed = Event::Finished(Outcome::Failed {
            code: Some("E1003".to_owned()),
            message: "gone".to_owned(),
        });
        let _ = model.update(Message::Vault(crate::vault::VaultMessage::Event(failed)));
        assert_eq!(model.notice(), None);
    }

    #[test]
    fn setting_off_nothing_is_notified() {
        let mut model = model(false);
        model.write = running(Phase::Write, 10);
        assert_eq!(model.notice(), None);
    }
}
