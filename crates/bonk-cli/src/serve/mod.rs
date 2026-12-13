mod jobs;
mod method;
mod methods;
mod params;
mod protocol;
#[cfg(test)]
mod tests;
mod transport;

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};

use bonk_hal::{Disk, EnumerateError, enumerate_disks};
use serde_json::{Value, json};

use crate::config::ViewDefaults;
use crate::errors::{Code, EXIT_CANCELLED, EXIT_RUNTIME_ERROR};
use crate::slot::JobSlot;
use crate::startup::Env;
use bonk_ops::job::{self, Io};

use jobs::{
    DiscKind, DiskKind, JobHandle, Kind, VaultKind, WatchHandle, start_or_fail, start_watch,
    stop_watch,
};
use method::Method;
use methods::quick;
use protocol::{Out, Request, failure};
use transport::{INTERRUPT_POLL, Incoming, REQUEST_LIMIT, read_lines};

pub(crate) use protocol::{schema_request, schema_response};

/// Bumped at each incompatible change.
pub(crate) const PROTOCOL: u32 = 1;

pub(crate) type EnumerateFn = Arc<dyn Fn() -> Result<Vec<Disk>, EnumerateError> + Send + Sync>;

pub(crate) type IoFactory = Arc<dyn Fn(Arc<AtomicBool>) -> Io + Send + Sync>;

pub(crate) type OpticalFactory = Arc<dyn Fn() -> job::Optical + Send + Sync>;

pub(crate) struct Config {
    pub(crate) enumerate: EnumerateFn,
    pub(crate) make_io: IoFactory,
    pub(crate) optical: OpticalFactory,
    pub(crate) config_path: Option<PathBuf>,
    pub(crate) vars: Vec<(String, String)>,
    pub(crate) view: ViewDefaults,
    pub(crate) interrupted: Arc<dyn Fn() -> bool + Send + Sync>,
    pub(crate) catalog: crate::catalog::Access,
}

#[derive(Default)]
struct State {
    /// Released before the response (`slot.rs`), while `thread.is_finished()` only becomes true afterwards
    /// and would wrongly refuse the next request.
    slot: JobSlot,
    job: Option<JobHandle>,
    watch: Option<WatchHandle>,
}

/// Answers an unreadable request or an unknown method itself.
fn parse(line: &str, out: &Out) -> Option<(Request, Method)> {
    let request: Request = match serde_json::from_str(line) {
        Ok(request) => request,
        Err(e) => {
            out.respond(
                &Value::Null,
                Err(failure(
                    Code::ProtocolError,
                    format!("unreadable request: {e}"),
                )),
            );
            return None;
        }
    };
    log::debug!(target: "bonk::cli", method = request.method.as_str(); "service request");
    let Some(method) = Method::from_name(&request.method) else {
        out.respond(
            &request.id,
            Err(failure(
                Code::ProtocolError,
                format!(
                    "unknown method: '{}' (see the 'methods' method)",
                    request.method
                ),
            )),
        );
        return None;
    };
    Some((request, method))
}

fn handle(line: &str, cfg: &Config, out: &Out, state: &mut State) {
    let Some((request, method)) = parse(line, out) else {
        return;
    };
    let id = &request.id;
    match method {
        Method::DiskWrite => start_or_fail(Kind::Disk(DiskKind::Write), &request, cfg, out, state),
        Method::DiskVerify => {
            start_or_fail(Kind::Disk(DiskKind::Verify), &request, cfg, out, state)
        }
        Method::DiskRepairGpt => {
            start_or_fail(Kind::Disk(DiskKind::Repair), &request, cfg, out, state)
        }
        Method::DiskFormat => {
            start_or_fail(Kind::Disk(DiskKind::Format), &request, cfg, out, state)
        }
        Method::DiscBurn => start_or_fail(Kind::Disc(DiscKind::Burn), &request, cfg, out, state),
        Method::DiscVerify => {
            start_or_fail(Kind::Disc(DiscKind::Verify), &request, cfg, out, state)
        }
        Method::DiscBackup => {
            start_or_fail(Kind::Disc(DiscKind::Backup), &request, cfg, out, state)
        }
        Method::VaultList => start_or_fail(Kind::Vault(VaultKind::List), &request, cfg, out, state),
        Method::VaultInit => start_or_fail(Kind::Vault(VaultKind::Init), &request, cfg, out, state),
        Method::VaultAdd => start_or_fail(Kind::Vault(VaultKind::Add), &request, cfg, out, state),
        Method::VaultRemove => {
            start_or_fail(Kind::Vault(VaultKind::Remove), &request, cfg, out, state)
        }
        Method::VaultUpdate => {
            start_or_fail(Kind::Vault(VaultKind::Update), &request, cfg, out, state)
        }
        Method::Cancel => {
            let running = state.slot.is_busy();
            if let (true, Some(job)) = (running, &state.job) {
                job.cancel.store(true, Ordering::SeqCst);
            }
            out.respond(id, Ok(json!({"cancelling": running})));
        }
        Method::WatchStart => out.respond(id, start_watch(&request.params, cfg, out, state)),
        Method::WatchStop => out.respond(
            id,
            Ok(json!({"watching": false, "was_watching": stop_watch(state)})),
        ),
        _ => out.respond(id, quick(method, &request.params, cfg)),
    }
}

pub(crate) fn serve(
    input: impl BufRead + Send + 'static,
    output: Box<dyn Write + Send>,
    cfg: &Config,
) -> u8 {
    let out = Out(Arc::new(Mutex::new(output)));
    out.send(&json!({"event": "ready", "protocol": PROTOCOL, "version": env!("CARGO_PKG_VERSION"), "os": std::env::consts::OS}));
    let mut state = State::default();
    let lines = read_lines(input);
    let mut interrupted = false;
    loop {
        if (cfg.interrupted)() {
            interrupted = true;
            break;
        }
        match lines.recv_timeout(INTERRUPT_POLL) {
            Ok(Incoming::Line(line)) if line.trim().is_empty() => {}
            Ok(Incoming::Line(line)) => handle(&line, cfg, &out, &mut state),
            Ok(Incoming::TooLong) => out.respond(
                &Value::Null,
                Err(failure(
                    Code::ProtocolError,
                    format!("request longer than {REQUEST_LIMIT} bytes"),
                )),
            ),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    shut_down(&mut state, interrupted)
}

/// Client gone or stop asked: the running operation stops between two blocks and answers. One that panicked
/// never sent its result: the service says so by its exit code.
fn shut_down(state: &mut State, interrupted: bool) -> u8 {
    let mut panicked = false;
    if let Some(job) = state.job.take() {
        job.cancel.store(true, Ordering::SeqCst);
        if job.thread.join().is_err() {
            log::error!(target: "bonk::cli", "the running operation panicked: its result was never sent");
            panicked = true;
        }
    }
    stop_watch(state);
    if panicked {
        EXIT_RUNTIME_ERROR
    } else if interrupted {
        EXIT_CANCELLED
    } else {
        0
    }
}

pub(crate) fn run_serve(env: &Env, view: ViewDefaults) -> u8 {
    let cfg = Config {
        enumerate: Arc::new(enumerate_disks),
        make_io: Arc::new(|cancel| job::Io::with_cancel(Some(cancel))),
        optical: Arc::new(job::Optical::system),
        config_path: env.config_path.clone(),
        vars: env.vars.clone(),
        view,
        interrupted: Arc::new(bonk_hal::interrupt::requested),
        catalog: crate::catalog::Access::default(),
    };
    bonk_hal::interrupt::install();
    serve(
        io::BufReader::new(io::stdin()),
        Box::new(io::stdout()),
        &cfg,
    )
}
