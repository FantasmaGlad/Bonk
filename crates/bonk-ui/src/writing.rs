// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use bonk_core::write::Phase;

use crate::model::Model;
use crate::recap;

pub(crate) const CANCELLED: &str = "E4003";
pub(crate) const WRITE_FAILED: &str = "E4001";
const MISMATCH: &str = "E4002";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Writing {
    pub image: String,
    pub target: String,
    pub(crate) name: String,
    pub(crate) burn: bool,
    pub(crate) test: bool,
    waiting: bool,
    seen: Option<Phase>,
    touched: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Support {
    Unchanged,
    Incomplete,
    Unchecked,
    Unreadable,
    Different,
    Tested,
}

impl Writing {
    pub(crate) fn waiting() -> Self {
        Self {
            waiting: true,
            ..Self::default()
        }
    }

    pub(crate) fn start(&mut self) {
        self.waiting = false;
    }

    pub(crate) fn see(&mut self, phase: Phase) {
        self.seen = Some(phase);
        self.touched |= !matches!(phase, Phase::Download | Phase::Source | Phase::Authorize);
    }

    pub(crate) fn last_seen(&self) -> Option<Phase> {
        self.seen
    }

    pub(crate) fn burning(&self) -> bool {
        let at_work = matches!(
            self.seen,
            Some(Phase::Erase | Phase::Write | Phase::Flush | Phase::Close)
        );
        self.burn && at_work
    }

    pub(crate) fn before_the_disk(&self) -> bool {
        !self.touched && matches!(self.seen, Some(Phase::Download | Phase::Source))
    }

    pub(crate) fn reads_back(&self) -> bool {
        self.touched && matches!(self.seen, Some(Phase::Verify | Phase::Source))
    }

    pub(crate) fn support(&self, code: Option<&str>, killed: bool) -> Option<Support> {
        if self.test {
            return Some(Support::Tested);
        }
        if self.seen == Some(Phase::Insert) {
            return None;
        }
        Some(match code {
            Some(MISMATCH) => Support::Different,
            Some(CANCELLED) if self.reads_back() => Support::Unchecked,
            Some(WRITE_FAILED) if !killed && self.burn && self.seen == Some(Phase::Verify) => {
                Support::Unreadable
            }
            None | Some(WRITE_FAILED) if self.burn && self.reads_back() => Support::Unchecked,
            _ if self.proved_unchanged(code) => Support::Unchanged,
            _ => Support::Incomplete,
        })
    }

    fn proved_unchanged(&self, code: Option<&str>) -> bool {
        if self.touched {
            return false;
        }
        self.waiting
            || self.burn
            || self.before_the_disk()
            || code.is_some_and(refuses_before_writing)
    }
}

fn refuses_before_writing(code: &str) -> bool {
    matches!(code, "E1003" | CANCELLED | "E4004")
        || code.starts_with("E2")
        || code.starts_with("E3")
}

impl Model {
    pub(crate) fn describe_write(&self, id: &str, image: &str) -> Writing {
        let lang = self.lang;
        let drive = self.drive(id);
        let disk = self.disks.iter().find(|disk| disk.id == id);
        let (target, name) = match (drive, disk) {
            (Some(drive), _) => (
                crate::burn::text::drive_line(lang, drive),
                drive.model.clone(),
            ),
            (None, Some(disk)) => (recap::target_line(lang, disk), disk.model.clone()),
            (None, None) => (id.to_owned(), id.to_owned()),
        };
        Writing {
            image: self.image_line(image),
            target,
            name,
            burn: drive.is_some(),
            test: drive.is_some() && self.burn.test,
            ..Writing::waiting()
        }
    }
}
