// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::{Duration, Instant};

const LONGEST: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub struct Retry {
    failures: u32,
    last: Option<Instant>,
}

impl Retry {
    pub(crate) fn failed(&mut self) -> bool {
        self.failures = self.failures.saturating_add(1);
        self.last = Some(Instant::now());
        self.failures == 1
    }

    pub(crate) fn succeeded(&mut self) {
        *self = Self::default();
    }

    fn wait(&self) -> Duration {
        Duration::from_secs(1 << self.failures.min(5)).min(LONGEST)
    }

    pub(crate) fn is_due(&self) -> bool {
        self.last.is_none_or(|last| last.elapsed() >= self.wait())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failure_waits_twice_longer_up_to_thirty_seconds() {
        let mut retry = Retry::default();
        assert!(retry.is_due());
        let waits: Vec<(bool, u64)> = (0..6)
            .map(|_| (retry.failed(), retry.wait().as_secs()))
            .collect();
        assert_eq!(
            waits,
            [
                (true, 2),
                (false, 4),
                (false, 8),
                (false, 16),
                (false, 30),
                (false, 30)
            ]
        );
        assert!(!retry.is_due());
        retry.last = retry.last.and_then(|last| last.checked_sub(LONGEST));
        assert!(retry.is_due());
        retry.succeeded();
        assert!(retry.failed(), "the first one again");
    }
}
