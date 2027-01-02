// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use bonk_net::Client;

use super::partial::{Partial, parse_content_range, unsatisfied_total};
use super::stream::{Event, Head, connect};
use super::{Advance, DownloadError, Hooks};

const ATTEMPTS_WITHOUT_PROGRESS: u32 = 5;
const POLL: Duration = Duration::from_millis(100);

enum Attempt {
    Complete,
    Retry(String),
}

pub(super) fn fill(
    agent: &Client,
    url: &str,
    partial: &mut Partial,
    hooks: &mut Hooks<'_>,
) -> Result<(), DownloadError> {
    let mut failures = 0;
    if hooks.size_limit.is_some_and(|limit| partial.done > limit) {
        partial.restart()?;
    }
    loop {
        let before = partial.done;
        match attempt(agent, url, partial, hooks)? {
            Attempt::Complete => return Ok(()),
            Attempt::Retry(message) => {
                failures = if partial.done > before {
                    1
                } else {
                    failures + 1
                };
                log::warn!(target: "bonk::catalog", attempt = failures, done = partial.done; "download interrupted: {message}");
                if failures >= ATTEMPTS_WITHOUT_PROGRESS {
                    return Err(DownloadError::Network(message));
                }
                (hooks.pause)(failures);
            }
        }
    }
}

fn attempt(
    agent: &Client,
    url: &str,
    partial: &mut Partial,
    hooks: &mut Hooks<'_>,
) -> Result<Attempt, DownloadError> {
    let from = partial.done;
    let events = connect(
        agent.clone(),
        url.to_owned(),
        from,
        partial.validator.clone(),
    );
    let head = match next_event(&events, hooks)? {
        Next::Event(Event::Head(head)) => head,
        Next::Event(Event::Failed(message)) => return Ok(Attempt::Retry(message)),
        Next::Silent => {
            return Ok(Attempt::Retry(format!(
                "{url}: the server no longer answers"
            )));
        }
        Next::Event(_) | Next::Gone => {
            return Ok(Attempt::Retry(format!("{url}: response lost")));
        }
    };
    match accept(head, url, partial)? {
        Accepted::Body(total) => {
            within(hooks.size_limit, total.unwrap_or(0), url, partial)?;
            receive(&events, url, total, partial, hooks)
        }
        Accepted::Done(attempt) => Ok(attempt),
    }
}

fn within(
    limit: Option<u64>,
    size: u64,
    url: &str,
    partial: &mut Partial,
) -> Result<(), DownloadError> {
    match limit {
        Some(limit) if size > limit => {
            partial.restart()?;
            Err(DownloadError::Inconsistent(format!(
                "{url}: more than the {limit} bytes expected"
            )))
        }
        _ => Ok(()),
    }
}

enum Accepted {
    Body(Option<u64>),
    Done(Attempt),
}

fn accept(head: Head, url: &str, partial: &mut Partial) -> Result<Accepted, DownloadError> {
    let from = partial.done;
    match head.status {
        200 => {
            partial.restart()?;
            partial.remember(head.validator)?;
            Ok(Accepted::Body(head.content_length))
        }
        206 => {
            let range = head.content_range.as_deref().and_then(parse_content_range);
            let Some((_, total)) = range.filter(|(start, _)| *start == from) else {
                partial.restart()?;
                return Err(DownloadError::Inconsistent(format!(
                    "{url}: partial response not starting at byte {from}"
                )));
            };
            if partial.validator.is_none() {
                partial.remember(head.validator)?;
            }
            Ok(Accepted::Body(total))
        }
        416 => {
            let total = head.content_range.as_deref().and_then(unsatisfied_total);
            if total == Some(from) {
                return Ok(Accepted::Done(Attempt::Complete));
            }
            partial.restart()?;
            Ok(Accepted::Done(Attempt::Retry(format!(
                "{url}: partial file longer than the original"
            ))))
        }
        status if status >= 500 || status == 408 || status == 429 => Ok(Accepted::Done(
            Attempt::Retry(format!("{url}: the server answers {status}")),
        )),
        status => Err(DownloadError::Refused {
            url: url.to_owned(),
            status,
        }),
    }
}

fn receive(
    events: &Receiver<Event>,
    url: &str,
    total: Option<u64>,
    partial: &mut Partial,
    hooks: &mut Hooks<'_>,
) -> Result<Attempt, DownloadError> {
    loop {
        match next_event(events, hooks)? {
            Next::Event(Event::Chunk(chunk)) => {
                let size = partial.done + chunk.len() as u64;
                within(hooks.size_limit, size, url, partial)?;
                partial.file.write_all(&chunk)?;
                partial.done += chunk.len() as u64;
                partial.received += chunk.len() as u64;
                (hooks.progress)(Advance {
                    done: partial.done,
                    received: partial.received,
                    total,
                });
            }
            Next::Event(Event::End) => {
                return Ok(match total {
                    Some(total) if partial.done != total => {
                        Attempt::Retry(format!("{url}: {} bytes received of {total}", partial.done))
                    }
                    _ => Attempt::Complete,
                });
            }
            Next::Event(Event::Failed(message)) => return Ok(Attempt::Retry(message)),
            Next::Silent => {
                return Ok(Attempt::Retry(format!(
                    "{url}: the server sends nothing more"
                )));
            }
            Next::Event(Event::Head(_)) | Next::Gone => {
                return Ok(Attempt::Retry(format!("{url}: response lost")));
            }
        }
    }
}

enum Next {
    Event(Event),
    Silent,
    Gone,
}

fn next_event(events: &Receiver<Event>, hooks: &Hooks<'_>) -> Result<Next, DownloadError> {
    let mut waited = Duration::ZERO;
    loop {
        if (hooks.cancelled)() {
            return Err(DownloadError::Cancelled);
        }
        let step = POLL.min(hooks.silence_limit.saturating_sub(waited));
        match events.recv_timeout(step) {
            Ok(event) => return Ok(Next::Event(event)),
            Err(RecvTimeoutError::Disconnected) => return Ok(Next::Gone),
            Err(RecvTimeoutError::Timeout) => {
                waited += step;
                if waited >= hooks.silence_limit {
                    return Ok(Next::Silent);
                }
            }
        }
    }
}
