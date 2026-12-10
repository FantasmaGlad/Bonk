use bonk_core::write::{Phase, Progress};
use bonk_hal::{Lang, format_size};

const BAR_WIDTH: usize = 20;

/// Terminal progress: one line per step, redrawn in place, a finished step kept on its own line.
#[derive(Default)]
pub(crate) struct Meter {
    step: u32,
    last: Option<Progress>,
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
                self.drawn = 0;
                Some(format!("{finished}\n{}", self.redraw(p, route)))
            }
            None => {
                self.step = 1;
                Some(self.redraw(p, route))
            }
            Some(_) if due => Some(self.redraw(p, route)),
            Some(_) => None,
        }
    }

    fn redraw(&mut self, p: &Progress, route: &str) -> String {
        let text = describe(self.step, p, route);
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
        Phase::Write => "write",
        Phase::Flush => "flushing buffers",
        Phase::Close => "closing the disc",
        Phase::Verify => "verification",
        Phase::Read => "reading the drive",
    }
}

fn describe(step: u32, p: &Progress, route: &str) -> String {
    let via = if p.phase == Phase::Download {
        format!(" via {route}")
    } else {
        String::new()
    };
    let head = format!("step {step}, {}{via}", phase_name(p.phase));
    let done = format_size(p.bytes_done, Lang::En);
    let rate = format_size(p.bytes_per_second as u64, Lang::En);
    match p.bytes_total.filter(|total| *total > 0) {
        Some(total) => {
            let ratio = (p.bytes_done as f64 / total as f64).clamp(0.0, 1.0);
            format!(
                "{head}  [{}] {:>3}%  {done} / {}  {rate}/s{}",
                bar(ratio),
                (ratio * 100.0) as u32,
                format_size(total, Lang::En),
                time_left(p, total)
            )
        }
        None => format!("{head}  {done}  {rate}/s"),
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
    if seconds < 60 {
        format!(", {seconds} s left")
    } else {
        format!(", {} min {:02} s left", seconds / 60, seconds % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(phase: Phase, done: u64, total: Option<u64>, rate: f64) -> Progress {
        Progress {
            phase,
            bytes_done: done,
            bytes_total: total,
            bytes_per_second: rate,
            elapsed_ms: 0,
        }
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
