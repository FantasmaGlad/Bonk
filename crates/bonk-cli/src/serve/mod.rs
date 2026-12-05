mod jobs;
mod methods;
mod params;
mod protocol;
#[cfg(test)]
mod tests;

use std::io::{self, BufRead, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bonk_hal::{Disk, EnumerateError, enumerate_disks};
use serde_json::{Value, json};

use crate::config::ViewDefaults;
use crate::errors::{Code, EXIT_CANCELLED, EXIT_RUNTIME_ERROR};
use crate::slot::JobSlot;
use crate::startup::Env;
use bonk_ops::job::{self, Io};

use jobs::{
    DiskKind, JobHandle, Kind, VaultKind, WatchHandle, start_or_fail, start_watch, stop_watch,
};
use methods::quick;
use protocol::{Out, Request, failure};

pub(crate) use protocol::{schema_request, schema_response};

/// Bumped at each incompatible change.
pub(crate) const PROTOCOL: u32 = 1;

pub(crate) type EnumerateFn = Arc<dyn Fn() -> Result<Vec<Disk>, EnumerateError> + Send + Sync>;

pub(crate) type IoFactory = Arc<dyn Fn(Arc<AtomicBool>) -> Io + Send + Sync>;

pub(crate) struct Config {
    pub(crate) enumerate: EnumerateFn,
    pub(crate) make_io: IoFactory,
    pub(crate) config_path: Option<PathBuf>,
    pub(crate) vars: Vec<(String, String)>,
    pub(crate) view: ViewDefaults,
    pub(crate) interrupted: Arc<dyn Fn() -> bool + Send + Sync>,
    pub(crate) catalog: crate::catalog::Access,
}

/// Name and description live here, and `handle` must handle every variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Ping,
    Version,
    Methods,
    DiskList,
    DiskInfo,
    Diagnose,
    Explain,
    Schema,
    ConfigList,
    ConfigGet,
    ConfigSet,
    ConfigReset,
    DebugFilter,
    WatchStart,
    WatchStop,
    Cancel,
    DiskWrite,
    DiskVerify,
    DiskRepairGpt,
    DiskFormat,
    Capabilities,
    CatalogList,
    VaultList,
    VaultInit,
    VaultAdd,
    VaultRemove,
    VaultUpdate,
}

#[derive(Default)]
struct State {
    /// Released before the response (`slot.rs`), while `thread.is_finished()` only becomes true afterwards
    /// and would wrongly refuse the next request.
    slot: JobSlot,
    job: Option<JobHandle>,
    watch: Option<WatchHandle>,
}

fn handle(line: &str, cfg: &Config, out: &Out, state: &mut State) {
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
            return;
        }
    };
    log::debug!(target: "bonk::cli", method = request.method.as_str(); "service request");
    let id = &request.id;
    let Some(method) = Method::from_name(&request.method) else {
        out.respond(
            id,
            Err(failure(
                Code::ProtocolError,
                format!(
                    "unknown method: '{}' (see the 'methods' method)",
                    request.method
                ),
            )),
        );
        return;
    };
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

const INTERRUPT_POLL: Duration = Duration::from_millis(100);

/// Longest request line: the largest real request is a few hundred bytes.
const REQUEST_LIMIT: u64 = 1 << 20;

enum Incoming {
    Line(String),
    /// Skipped up to its end of line, never held in memory.
    TooLong,
}

/// Next line of at most `limit` bytes; `None` at end of input or on a read error.
fn next_line(input: &mut impl BufRead, limit: u64) -> Option<Incoming> {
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
fn read_lines(mut input: impl BufRead + Send + 'static) -> Receiver<Incoming> {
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

impl Method {
    const ALL: [Self; 27] = [
        Self::Ping,
        Self::Version,
        Self::Methods,
        Self::DiskList,
        Self::DiskInfo,
        Self::Diagnose,
        Self::Explain,
        Self::Schema,
        Self::ConfigList,
        Self::ConfigGet,
        Self::ConfigSet,
        Self::ConfigReset,
        Self::DebugFilter,
        Self::WatchStart,
        Self::WatchStop,
        Self::Cancel,
        Self::DiskWrite,
        Self::DiskVerify,
        Self::DiskRepairGpt,
        Self::DiskFormat,
        Self::Capabilities,
        Self::CatalogList,
        Self::VaultList,
        Self::VaultInit,
        Self::VaultAdd,
        Self::VaultRemove,
        Self::VaultUpdate,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Ping => "ping",
            Self::Version => "version",
            Self::Methods => "methods",
            Self::DiskList => "disk.list",
            Self::DiskInfo => "disk.info",
            Self::Diagnose => "diagnose",
            Self::Explain => "explain",
            Self::Schema => "schema",
            Self::ConfigList => "config.list",
            Self::ConfigGet => "config.get",
            Self::ConfigSet => "config.set",
            Self::ConfigReset => "config.reset",
            Self::DebugFilter => "debug.filter",
            Self::WatchStart => "watch.start",
            Self::WatchStop => "watch.stop",
            Self::Cancel => "cancel",
            Self::DiskWrite => "disk.write",
            Self::DiskVerify => "disk.verify",
            Self::DiskRepairGpt => "disk.repair_gpt",
            Self::DiskFormat => "disk.format",
            Self::Capabilities => "capabilities",
            Self::CatalogList => "catalog.list",
            Self::VaultList => "vault.list",
            Self::VaultInit => "vault.init",
            Self::VaultAdd => "vault.add",
            Self::VaultRemove => "vault.remove",
            Self::VaultUpdate => "vault.update",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Ping => "answers pong",
            Self::Version => "Bonk version, system, protocol",
            Self::Methods => "list of methods",
            Self::DiskList => "bonk disk list: disks and verdicts",
            Self::DiskInfo => "bonk disk info: detail of a disk",
            Self::Diagnose => "bonk diagnose: support report",
            Self::Explain => "bonk explain: meaning of an error code",
            Self::Schema => "bonk schema: JSON Schema of an output",
            Self::ConfigList => "bonk config list",
            Self::ConfigGet => "bonk config get",
            Self::ConfigSet => "bonk config set",
            Self::ConfigReset => "bonk config reset",
            Self::DebugFilter => "bonk debug filter: filter rules",
            Self::WatchStart => "disks_changed events on each list change",
            Self::WatchStop => "stops watching",
            Self::Cancel => "cancels the running write operation",
            Self::DiskWrite => "bonk disk write: writes an image (long operation)",
            Self::DiskVerify => "bonk disk verify: compares without writing (long operation)",
            Self::DiskRepairGpt => "bonk disk repair-gpt (long operation)",
            Self::DiskFormat => "bonk format: table and filesystem (long operation)",
            Self::Capabilities => "bonk capabilities: what this host allows",
            Self::CatalogList => "bonk catalog list: images of the signed catalog",
            Self::VaultList => "bonk vault list: ISO images on a vault",
            Self::VaultInit => {
                "bonk vault init: prepares a vault, erases the disk (long operation)"
            }
            Self::VaultAdd => "bonk vault add: copies an ISO to a vault (long operation)",
            Self::VaultRemove => "bonk vault remove: removes an ISO from a vault",
            Self::VaultUpdate => "bonk vault update: GRUB and menu of the catalog (long operation)",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
}

pub(crate) fn run_serve(env: &Env, view: ViewDefaults) -> u8 {
    let cfg = Config {
        enumerate: Arc::new(enumerate_disks),
        make_io: Arc::new(|cancel| job::Io::with_cancel(Some(cancel))),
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
