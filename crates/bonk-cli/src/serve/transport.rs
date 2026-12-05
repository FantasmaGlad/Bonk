use std::io::{BufRead, Read};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

pub(super) const INTERRUPT_POLL: Duration = Duration::from_millis(100);

/// Longest request line: the largest real request is a few hundred bytes.
pub(super) const REQUEST_LIMIT: u64 = 1 << 20;

pub(super) enum Incoming {
    Line(String),
    /// Skipped up to its end of line, never held in memory.
    TooLong,
}

/// Next line of at most `limit` bytes; `None` at end of input or on a read error.
pub(super) fn next_line(input: &mut impl BufRead, limit: u64) -> Option<Incoming> {
    let mut bytes = Vec::new();
    let read = input
        .by_ref()
        .take(limit + 1)
        .read_until(b'\n', &mut bytes)
        .ok()?;
    if read == 0 {
        return None;
    }
    if bytes.last() != Some(&b'\n') && read as u64 > limit {
        loop {
            bytes.clear();
            let read = input
                .by_ref()
                .take(limit)
                .read_until(b'\n', &mut bytes)
                .ok()?;
            if read == 0 || bytes.last() == Some(&b'\n') {
                return Some(Incoming::TooLong);
            }
        }
    }
    String::from_utf8(bytes).ok().map(Incoming::Line)
}

/// On a separate thread: the service loop never blocks on a read and sees a stop even when the client is
/// silent.
pub(super) fn read_lines(mut input: impl BufRead + Send + 'static) -> Receiver<Incoming> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        while let Some(incoming) = next_line(&mut input, REQUEST_LIMIT) {
            if sender.send(incoming).is_err() {
                break;
            }
        }
    });
    receiver
}
