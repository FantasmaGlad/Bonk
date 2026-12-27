// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::time::{Duration, Instant};

use super::Notice;

const PACE: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub struct Throttle {
    previous: Option<(String, Instant)>,
}

impl Throttle {
    pub fn admit(&mut self, notice: &Notice, now: Instant) -> bool {
        let admitted = notice.last
            || self.previous.as_ref().is_none_or(|(title, at)| {
                *title != notice.title || now.duration_since(*at) >= PACE
            });
        if admitted {
            self.previous = (!notice.last).then(|| (notice.title.clone(), now));
        }
        admitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(title: &str, last: bool) -> Notice {
        Notice {
            title: title.to_owned(),
            body: String::new(),
            percent: None,
            last,
        }
    }

    #[test]
    fn one_notification_per_second_except_on_step_change() {
        let start = Instant::now();
        let mut throttle = Throttle::default();
        assert!(throttle.admit(&notice("Writing", false), start));
        assert!(!throttle.admit(
            &notice("Writing", false),
            start + Duration::from_millis(400)
        ));
        assert!(throttle.admit(
            &notice("Verifying", false),
            start + Duration::from_millis(500)
        ));
        assert!(throttle.admit(
            &notice("Verifying", false),
            start + Duration::from_millis(1500)
        ));
    }

    #[test]
    fn end_always_passes_and_the_next_starts_over() {
        let start = Instant::now();
        let mut throttle = Throttle::default();
        assert!(throttle.admit(&notice("Writing", false), start));
        assert!(throttle.admit(&notice("Drive ready", true), start));
        assert!(throttle.admit(&notice("Writing", false), start));
    }
}
