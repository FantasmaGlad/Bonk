use bonk_core::write::{Phase, Progress};
use bonk_hal::{Lang, format_size};

const BAR_WIDTH: usize = 20;

/// Terminal progress: one line per step, redrawn in place, a finished step kept on its own line.
#[derive(Default)]
pub(crate) struct Meter {
    step: u32,
    last: Option<Progress>,
    since_ms: u64,
    drawn: usize,
}

impl Meter {
    /// `due`: the caller's throttle allows a redraw. A new step always redraws, after the final state of the
    /// previous one.
    pub(crate) fn update(&mut self, p: &Progress, due: bool, route: &str) -> Option<String> {
        let previous = self.last.replace(p.clone());
        match previous {
            Some(before) if before.phase != p.phase => {
                let finished = self.redraw(&before, route);
                self.step += 1;
                self.since_ms = p.elapsed_ms;
                self.drawn = 0;
                Some(format!("{finished}\n{}", self.redraw(p, route)))
            }
            None => {
                self.step = 1;
                self.since_ms = p.elapsed_ms;
                Some(self.redraw(p, route))
            }
            Some(_) if due => Some(self.redraw(p, route)),
            Some(_) => None,
        }
    }

    fn redraw(&mut self, p: &Progress, route: &str) -> String {
        let seconds = p.elapsed_ms.saturating_sub(self.since_ms) / 1000;
        let text = describe(self.step, p, seconds, route);
        let width = text.chars().count();
        let padding = " ".repeat(self.drawn.saturating_sub(width));
        self.drawn = width;
        format!("\r{text}{padding}")
    }
}

pub(crate) fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Download => "download",
        Phase::Authorize => "system authorization",
        Phase::Source => "hash check",
        Phase::Erase => "erasing the disc",
        Phase::Write => "write",
        Phase::Flush => "flushing buffers",
        Phase::Close => "closing the disc",
        Phase::Verify => "verification",
        Phase::Read => "reading the drive",
        Phase::Insert => "insert the next blank disc",
    }
}

fn describe(step: u32, p: &Progress, seconds: u64, route: &str) -> String {
    let via = if p.phase == Phase::Download {
        format!(" via {route}")
    } else {
        String::new()
    };
    let copy = p
        .copy
        .map(|copy| format!("copy {} of {}, ", copy.number, copy.of))
        .unwrap_or_default();
    let head = format!("step {step}, {copy}{}{via}", phase_name(p.phase));
    if matches!(
        p.phase,
        Phase::Authorize | Phase::Erase | Phase::Flush | Phase::Close | Phase::Insert
    ) {
        return waiting(head, p, seconds);
    }
    let done = format_size(p.bytes_done, Lang::En);
    let rate = format_size(p.bytes_per_second as u64, Lang::En);
    match p.bytes_total.filter(|total| *total > 0) {
        Some(total) => {
            let ratio = (p.bytes_done as f64 / total as f64).clamp(0.0, 1.0);
            let tail = if p.bytes_done >= total {
                elapsed(seconds, ", ")
            } else {
                time_left(p, total)
            };
            format!(
                "{head}  [{}] {:>3}%  {done} / {}  {rate}/s{tail}",
                bar(ratio),
                (ratio * 100.0) as u32,
                format_size(total, Lang::En),
            )
        }
        None => format!("{head}  {done}  {rate}/s{}", elapsed(seconds, ", ")),
    }
}

fn waiting(head: String, p: &Progress, seconds: u64) -> String {
    let percent = p
        .bytes_total
        .filter(|total| p.bytes_done < *total)
        .map(|total| format!("  {:>3}%", p.bytes_done * 100 / total))
        .unwrap_or_default();
    format!("{head}{percent}{}", elapsed(seconds, "  "))
}

fn elapsed(seconds: u64, separator: &str) -> String {
    if seconds == 0 {
        String::new()
    } else {
        format!("{separator}{}", duration(seconds))
    }
}

fn duration(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} s")
    } else {
        format!("{} min {:02} s", seconds / 60, seconds % 60)
    }
}

fn bar(ratio: f64) -> String {
    let filled = ((ratio * BAR_WIDTH as f64).round() as usize).min(BAR_WIDTH);
    format!("{}{}", "=".repeat(filled), " ".repeat(BAR_WIDTH - filled))
}

fn time_left(p: &Progress, total: u64) -> String {
    if p.bytes_per_second <= 0.0 || p.bytes_done >= total {
        return String::new();
    }
    let seconds = ((total - p.bytes_done) as f64 / p.bytes_per_second).ceil() as u64;
    format!(", {} left", duration(seconds))
}

#[cfg(test)]
mod tests {
    use bonk_core::write::CopyNumber;

    use super::*;

    fn at(phase: Phase, done: u64, total: Option<u64>, rate: f64) -> Progress {
        Progress {
            phase,
            bytes_done: done,
            bytes_total: total,
            bytes_per_second: rate,
            elapsed_ms: 0,
            copy: None,
        }
    }

    fn later(p: Progress, elapsed_ms: u64) -> Progress {
        Progress { elapsed_ms, ..p }
    }

    #[test]
    fn a_wait_shows_the_time_spent_in_its_step() {
        let mut meter = Meter::default();
        meter.update(
            &later(at(Phase::Write, 100, Some(100), 1.0), 9_000),
            true,
            "direct",
        );
        let started = meter
            .update(
                &later(at(Phase::Close, 100, Some(100), 0.0), 9_500),
                false,
                "direct",
            )
            .unwrap_or_default();
        assert!(
            started.ends_with("\rstep 2, closing the disc"),
            "{started:?}"
        );
        let later_on = meter.update(
            &later(at(Phase::Close, 25, Some(100), 0.0), 74_600),
            true,
            "direct",
        );
        assert_eq!(
            later_on.as_deref(),
            Some("\rstep 2, closing the disc   25%  1 min 05 s")
        );
    }

    #[test]
    fn a_wait_without_a_known_share_shows_no_percentage() {
        let mut meter = Meter::default();
        meter.update(&at(Phase::Source, 100, Some(100), 1.0), true, "direct");
        let started = meter
            .update(&later(at(Phase::Erase, 0, None, 0.0), 500), false, "direct")
            .unwrap_or_default();
        assert!(
            started.ends_with("\rstep 2, erasing the disc"),
            "{started:?}"
        );
        let later_on = meter.update(
            &later(at(Phase::Erase, 0, None, 0.0), 20_600),
            true,
            "direct",
        );
        assert_eq!(
            later_on.as_deref(),
            Some("\rstep 2, erasing the disc  20 s")
        );
    }

    #[test]
    fn a_disc_awaited_names_its_copy() {
        let mut meter = Meter::default();
        let awaited = |elapsed_ms| Progress {
            copy: Some(CopyNumber { number: 2, of: 3 }),
            ..later(at(Phase::Insert, 0, None, 0.0), elapsed_ms)
        };
        meter.update(&at(Phase::Verify, 100, Some(100), 1.0), true, "direct");
        let started = meter
            .update(&awaited(0), true, "direct")
            .unwrap_or_default();
        assert!(
            started.ends_with("\rstep 2, copy 2 of 3, insert the next blank disc"),
            "{started:?}"
        );
        assert_eq!(
            meter.update(&awaited(12_000), true, "direct").as_deref(),
            Some("\rstep 2, copy 2 of 3, insert the next blank disc  12 s")
        );
    }

    #[test]
    fn a_finished_step_keeps_its_duration() {
        let mut meter = Meter::default();
        meter.update(&at(Phase::Write, 0, Some(100), 0.0), true, "direct");
        let done = meter.update(
            &later(at(Phase::Write, 100, Some(100), 5.0), 20_000),
            true,
            "direct",
        );
        assert_eq!(
            done.as_deref(),
            Some("\rstep 1, write  [====================] 100%  100 B / 100 B  5 B/s, 20 s")
        );
    }

    #[test]
    fn line_shows_step_bar_rate_and_time_left() {
        let mut meter = Meter::default();
        let shown = meter.update(
            &at(Phase::Write, 50_000_000, Some(100_000_000), 10_000_000.0),
            true,
            "direct",
        );
        assert_eq!(
            shown.as_deref(),
            Some(
                "\rstep 1, write  [==========          ]  50%  50.0 MB / 100.0 MB  10.0 MB/s, 5 s left"
            )
        );
    }

    #[test]
    fn download_names_its_route() {
        let mut meter = Meter::default();
        let shown = meter.update(
            &at(Phase::Download, 0, None, 0.0),
            true,
            "proxy socks5h://user:***@127.0.0.1:9050",
        );
        assert_eq!(
            shown.as_deref(),
            Some("\rstep 1, download via proxy socks5h://user:***@127.0.0.1:9050  0 B  0 B/s")
        );
    }

    #[test]
    fn a_new_step_keeps_the_finished_one_on_its_line() {
        let mut meter = Meter::default();
        meter.update(&at(Phase::Write, 10, Some(100), 1.0), true, "direct");
        assert_eq!(
            meter.update(&at(Phase::Write, 100, Some(100), 1.0), false, "direct"),
            None
        );
        let shown = meter
            .update(&at(Phase::Flush, 100, Some(100), 1.0), false, "direct")
            .unwrap_or_default();
        let (finished, next) = shown.split_once('\n').unwrap_or_default();
        assert!(
            finished.contains("step 1, write") && finished.contains("100%"),
            "{finished}"
        );
        assert!(next.starts_with("\rstep 2, flushing buffers"), "{next}");
    }

    #[test]
    fn a_shorter_line_erases_the_longer_one() {
        let mut meter = Meter::default();
        let long = meter
            .update(
                &at(Phase::Write, 1, Some(1_000_000_000), 1.0),
                true,
                "direct",
            )
            .unwrap_or_default();
        let short = meter
            .update(
                &at(Phase::Write, 999_999_999, Some(1_000_000_000), 1e9),
                true,
                "direct",
            )
            .unwrap_or_default();
        assert!(
            short.chars().count() >= long.chars().count(),
            "{long:?} {short:?}"
        );
    }

    #[test]
    fn time_left_counts_minutes() {
        let p = at(Phase::Write, 0, Some(125), 1.0);
        assert_eq!(time_left(&p, 125), ", 2 min 05 s left");
    }
}
