// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::{Duration, Instant};

use bonk_core::write::Phase;

use crate::model::{Effect, Effects, Focus, Message, Model, Nav, WriteState};
use crate::stop::Job;
use crate::vault::{VaultAction, VaultState};

pub const PATIENCE: Duration = Duration::from_secs(10);
pub const SILENCE: Duration = Duration::from_secs(120);

const JOBS: [Job; 3] = [Job::Write, Job::Vault, Job::Download];

#[derive(Debug, Default)]
pub enum Closing {
    #[default]
    No,
    Asked {
        before: Option<Focus>,
    },
    Stopping {
        since: Instant,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseDialog {
    pub title: &'static str,
    pub text: String,
    pub choices: Option<CloseChoices>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseChoices {
    pub keep_going: &'static str,
    pub cancel: &'static str,
}

impl Model {
    #[must_use]
    pub fn work_at_stake(&self) -> Option<Job> {
        JOBS.into_iter().find(|job| self.at_stake(*job))
    }

    fn at_stake(&self, job: Job) -> bool {
        match job {
            Job::Write => matches!(self.write, WriteState::Running { .. }),
            Job::Vault => self.vault_at_stake().is_some(),
            Job::Download => self.downloading(),
        }
    }

    pub(crate) fn closes(&self) -> bool {
        matches!(self.closing, Closing::Stopping { .. })
    }

    fn vault_at_stake(&self) -> Option<VaultAction> {
        match &self.vault {
            VaultState::Busy { action, .. } if *action != VaultAction::List => Some(*action),
            _ => None,
        }
    }

    pub(crate) fn apply_closing(&mut self, message: Message) -> Effects {
        match (message, &self.closing) {
            (Message::CloseRequested, Closing::No) => {
                if self.work_at_stake().is_none() {
                    return vec![Effect::Exit];
                }
                let before = self.focus.replace(Focus::KeepGoing);
                self.closing = Closing::Asked { before };
            }
            (Message::CloseRequested, Closing::Stopping { .. }) if self.may_leave_behind() => {
                return vec![Effect::Exit];
            }
            (Message::KeepGoing, Closing::Asked { .. }) => self.give_up_closing(),
            (Message::CancelAndClose, Closing::Asked { .. }) => {
                self.focus = None;
                self.closing = Closing::Stopping {
                    since: Instant::now(),
                };
                return self.stop_everything();
            }
            _ => {}
        }
        Vec::new()
    }

    fn stop_everything(&mut self) -> Effects {
        JOBS.into_iter().flat_map(|job| self.stop(job)).collect()
    }

    fn give_up_closing(&mut self) {
        if let Closing::Asked { before } = std::mem::take(&mut self.closing) {
            self.focus = before;
            self.fix_focus();
        }
    }

    pub(crate) fn settle_closing(&mut self) -> Effects {
        if self.work_at_stake().is_some() {
            return Vec::new();
        }
        match self.closing {
            Closing::No => Vec::new(),
            Closing::Asked { .. } => {
                self.give_up_closing();
                Vec::new()
            }
            Closing::Stopping { .. } => {
                self.closing = Closing::No;
                vec![Effect::Exit]
            }
        }
    }

    fn closing_for(&self, patience: Duration) -> bool {
        matches!(&self.closing, Closing::Stopping { since } if since.elapsed() >= patience)
    }

    fn may_leave_behind(&self) -> bool {
        self.stops_behind() || self.gives_up()
    }

    fn stops_behind(&self) -> bool {
        let told = JOBS
            .into_iter()
            .all(|job| !self.at_stake(job) || self.stop_sent_to(job));
        self.closing_for(PATIENCE) && told && !self.burning() && !self.updates_grub()
    }

    fn gives_up(&self) -> bool {
        self.closing_for(SILENCE) && !self.burning()
    }

    fn updates_grub(&self) -> bool {
        self.vault_at_stake() == Some(VaultAction::Update)
            && !matches!(
                self.phase_of(Job::Vault),
                Some(Phase::Download | Phase::Authorize)
            )
    }

    fn phase_of(&self, job: Job) -> Option<Phase> {
        match (job, &self.vault) {
            (Job::Write, _) => self.writing.last_seen(),
            (Job::Vault, VaultState::Busy { phase, .. }) => *phase,
            (Job::Vault, _) => None,
            (Job::Download, _) => Some(Phase::Download),
        }
    }

    #[must_use]
    pub fn close_dialog(&self) -> Option<CloseDialog> {
        let job = self.work_at_stake()?;
        let (text, choices) = match &self.closing {
            Closing::No => return None,
            Closing::Asked { .. } => (self.close_warning(job), Some(self.close_choices())),
            Closing::Stopping { .. } => (self.close_progress(job), None),
        };
        Some(CloseDialog {
            title: self.close_title(job),
            text,
            choices,
        })
    }

    fn close_choices(&self) -> CloseChoices {
        CloseChoices {
            keep_going: self.lang.pick("Keep going", "Continuer"),
            cancel: self.lang.pick("Cancel and close", "Annuler et fermer"),
        }
    }

    fn close_title(&self, job: Job) -> &'static str {
        match job {
            Job::Write if self.writing.burn => self
                .lang
                .pick("A BURN IS RUNNING", "UNE GRAVURE EST EN COURS"),
            Job::Write => self
                .lang
                .pick("A WRITE IS RUNNING", "UNE ÉCRITURE EST EN COURS"),
            Job::Vault => self.lang.pick(
                "A VAULT ACTION IS RUNNING",
                "UNE ACTION SUR LE COFFRE EST EN COURS",
            ),
            Job::Download => self
                .lang
                .pick("A DOWNLOAD IS RUNNING", "UN TÉLÉCHARGEMENT EST EN COURS"),
        }
    }

    fn close_warning(&self, job: Job) -> String {
        let line = match job {
            Job::Write => return self.close_warning_of_a_write(),
            Job::Vault if self.phase_of(job) == Some(Phase::Download) => self.not_yet_changed(),
            Job::Vault => match self.vault_at_stake() {
                Some(VaultAction::Add) => self.lang.pick(
                    "Closing cancels the copy; the images already on the vault stay.",
                    "Fermer annule la copie ; les images déjà sur le coffre restent.",
                ),
                Some(VaultAction::Update) if self.updates_grub() => self.uninterrupted(),
                Some(VaultAction::Update) => self.not_yet_changed(),
                _ => {
                    let disk = self.vault_disk.as_ref().map(|disk| disk.model.as_str());
                    return self.left_unusable(disk.or(self.vault.disk_id()));
                }
            },
            Job::Download => self.lang.pick(
                "Closing cancels it. What is received is kept: the next one resumes there.",
                "Fermer l'annule. Ce qui est reçu est gardé : le prochain reprendra là.",
            ),
        };
        line.to_owned()
    }

    fn close_warning_of_a_write(&self) -> String {
        let line = if self.writing.burn {
            self.close_warning_of_a_burn()
        } else if self.writing.before_the_disk() {
            self.not_yet_changed()
        } else if self.writing.reads_back() {
            self.lang.pick(
                "The image is written; closing stops its check.",
                "L'image est écrite ; fermer arrête son contrôle.",
            )
        } else {
            let name = Some(self.writing.name.as_str()).filter(|name| !name.is_empty());
            return self.left_unusable(name.or(self.write.disk_id()));
        };
        line.to_owned()
    }

    fn close_warning_of_a_burn(&self) -> &'static str {
        if self.burning() {
            self.burn_note()
        } else if self.writing.last_seen() == Some(Phase::Insert) {
            self.lang.pick(
                "Closing cancels the copies left. The discs already burned stay as they are.",
                "Fermer annule les copies restantes. Les disques déjà gravés restent tels quels.",
            )
        } else if self.writing.reads_back() {
            self.lang.pick(
                "The image is burned; closing stops its check.",
                "L'image est gravée ; fermer arrête son contrôle.",
            )
        } else {
            self.lang.pick(
                "Closing cancels it. The disc has not been changed yet.",
                "Fermer l'annule. Le disque n'a pas encore été modifié.",
            )
        }
    }

    fn not_yet_changed(&self) -> &'static str {
        self.lang.pick(
            "Closing cancels it. The drive has not been changed yet.",
            "Fermer l'annule. Le disque n'a pas encore été modifié.",
        )
    }

    fn left_unusable(&self, disk: Option<&str>) -> String {
        let disk = disk.unwrap_or_default();
        match self.lang {
            bonk_hal::Lang::En => {
                format!("Closing cancels it and leaves {disk} unusable until it is written again.")
            }
            bonk_hal::Lang::Fr => format!(
                "Fermer l'annule et laisse {disk} inutilisable jusqu'à une nouvelle écriture."
            ),
        }
    }

    fn uninterrupted(&self) -> &'static str {
        self.lang.pick(
            "This step is not interrupted: Bonk closes when it ends.",
            "Cette étape ne s'interrompt pas : Bonk se fermera à la fin.",
        )
    }

    fn close_progress(&self, job: Job) -> String {
        let line = if self.burning() {
            self.burn_note()
        } else if self.stops_behind() {
            self.without_an_answer(job)
        } else if self.gives_up() {
            self.given_up(job)
        } else if job == Job::Vault && self.updates_grub() {
            self.uninterrupted()
        } else {
            self.lang.pick(
                "Stopping, then Bonk closes...",
                "Arrêt en cours, puis Bonk se ferme...",
            )
        };
        line.to_owned()
    }

    fn without_an_answer(&self, job: Job) -> &'static str {
        match self.phase_of(job) {
            Some(Phase::Authorize) => self.lang.pick(
                "The authorization window of the system is waiting: answer it or close it. Close Bonk again to quit now; the stop goes on in the background.",
                "La fenêtre d'autorisation du système attend : répondez-y ou fermez-la. Fermez de nouveau Bonk pour quitter maintenant ; l'arrêt continue en arrière-plan.",
            ),
            Some(Phase::Download) => self.lang.pick(
                "The network does not answer. Close again to quit now; the stop goes on in the background.",
                "Le réseau ne répond pas. Fermez de nouveau pour quitter maintenant ; l'arrêt continue en arrière-plan.",
            ),
            _ => self.lang.pick(
                "The drive does not answer. Close again to quit now; the stop goes on in the background.",
                "Le disque ne répond pas. Fermez de nouveau pour quitter maintenant ; l'arrêt continue en arrière-plan.",
            ),
        }
    }

    fn given_up(&self, job: Job) -> &'static str {
        match (job, self.vault_at_stake()) {
            (Job::Download, _) => self.lang.pick(
                "The stop has had no answer for two minutes. Close again to quit now.",
                "L'arrêt est sans réponse depuis deux minutes. Fermez de nouveau pour quitter maintenant.",
            ),
            (Job::Vault, Some(VaultAction::Update)) => self.lang.pick(
                "The stop has had no answer for two minutes. Close again to quit now: GRUB will then have to be updated again.",
                "L'arrêt est sans réponse depuis deux minutes. Fermez de nouveau pour quitter maintenant : GRUB sera alors à mettre à jour de nouveau.",
            ),
            (Job::Vault, Some(VaultAction::Add)) => self.lang.pick(
                "The stop has had no answer for two minutes. Close again to quit now: the image will then have to be added again.",
                "L'arrêt est sans réponse depuis deux minutes. Fermez de nouveau pour quitter maintenant : l'image sera alors à ajouter de nouveau.",
            ),
            _ => self.lang.pick(
                "The stop has had no answer for two minutes. Close again to quit now: this drive will then have to be done again in full.",
                "L'arrêt est sans réponse depuis deux minutes. Fermez de nouveau pour quitter maintenant : ce support sera alors à refaire en entier.",
            ),
        }
    }

    pub(crate) fn navigate_closing(&mut self, nav: Nav) -> Option<Effects> {
        match self.closing {
            Closing::No => None,
            Closing::Stopping { .. } => Some(Vec::new()),
            Closing::Asked { .. } => {
                let message = match (nav, &self.focus) {
                    (Nav::Escape, _) => Message::KeepGoing,
                    (Nav::Activate, Some(Focus::CancelAndClose)) => Message::CancelAndClose,
                    (Nav::Activate, _) => Message::KeepGoing,
                    (_, Some(Focus::KeepGoing)) => {
                        self.focus = Some(Focus::CancelAndClose);
                        return Some(Vec::new());
                    }
                    _ => {
                        self.focus = Some(Focus::KeepGoing);
                        return Some(Vec::new());
                    }
                };
                Some(self.apply(message))
            }
        }
    }
}

#[cfg(test)]
mod leaving_tests;
#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod tests;
