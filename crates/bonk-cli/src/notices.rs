// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::{Control, Progress};
use bonk_hal::Lang;
use bonk_hal::notify::{Notice, Notifications, Step};
use bonk_ops::job::JobError;

use crate::errors::Code;

pub(crate) struct Opener(Box<dyn Fn() -> Notifications>);

impl Default for Opener {
    fn default() -> Self {
        Self(Box::new(Notifications::start))
    }
}

impl Opener {
    #[cfg(test)]
    pub(crate) fn new(open: impl Fn() -> Notifications + 'static) -> Self {
        Self(Box::new(open))
    }

    pub(crate) fn open(&self, on: bool) -> Notices {
        Notices(on.then(|| (self.0)()))
    }
}

pub(crate) struct Notices(Option<Notifications>);

impl Notices {
    pub(crate) fn progress(&mut self, progress: &Progress) {
        self.send(&Step::Progress {
            phase: progress.phase,
            done: progress.bytes_done,
            total: progress.bytes_total,
        });
    }

    pub(crate) fn watch<T>(
        &mut self,
        shown: &mut dyn FnMut(&Progress) -> Control,
        work: impl FnOnce(&mut dyn FnMut(&Progress) -> Control) -> Result<T, JobError>,
        done: impl FnOnce(&T) -> Option<Step>,
    ) -> Result<T, JobError> {
        let result = work(&mut |update| {
            self.progress(update);
            shown(update)
        });
        self.end(&result, done);
        result
    }

    pub(crate) fn end<T>(
        &mut self,
        result: &Result<T, JobError>,
        done: impl FnOnce(&T) -> Option<Step>,
    ) {
        let step = match result {
            Ok(value) => done(value),
            Err(error) if error.code == Code::Cancelled => Some(Step::Cancelled),
            Err(error) => Some(Step::Failed {
                message: format!("{}: {}", error.code.id(), error.message),
            }),
        };
        if let Some(step) = step {
            self.send(&step);
        }
    }

    fn send(&mut self, step: &Step) {
        if let Some(notifications) = &mut self.0 {
            notifications.send(Notice::new(step, Lang::En));
        }
    }
}
