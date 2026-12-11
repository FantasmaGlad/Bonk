use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use bonk_ops::job;
use clap::{CommandFactory, FromArgMatches};

use crate::config::{self, ViewDefaults};
use crate::errors::{Code, EXIT_USAGE, report};
use crate::fixture_guard::fixture_reads;
use crate::grammar::{Cli, Command};
use crate::logging::{LogFormat, Settings};
use crate::{catalog, network};

#[derive(Default)]
pub(crate) struct Env {
    pub(crate) bonk_log: Option<String>,
    pub(crate) config_path: Option<PathBuf>,
    pub(crate) vars: Vec<(String, String)>,
    pub(crate) io: job::Io,
    pub(crate) optical: job::Optical,
    pub(crate) catalog: catalog::Access,
    pub(crate) notices: crate::notices::Opener,
    pub(crate) privileged: bool,
    /// Built without the window: with no command, the help is the expected answer.
    pub(crate) windowless: bool,
    pub(crate) installs_route: bool,
}

impl Env {
    pub(crate) fn from_process() -> Self {
        let var = |name: &str| std::env::var(name).ok();
        Self {
            bonk_log: var("BONK_LOG"),
            config_path: config::default_path(&var),
            vars: std::env::vars()
                .filter(|(name, _)| name.starts_with("BONK_"))
                .collect(),
            io: job::Io::default(),
            optical: job::Optical::default(),
            catalog: catalog::Access::default(),
            notices: crate::notices::Opener::default(),
            privileged: bonk_hal::platform::current().is_privileged(),
            windowless: false,
            installs_route: true,
        }
    }
}

/// An unreadable file does not stop a read command (defaults, warning in the log); `bonk config` reports it
/// itself.
pub(crate) fn stored_settings(
    stored: Result<Option<config::Stored>, String>,
    env: &Env,
) -> (ViewDefaults, LogFormat, Option<String>) {
    let (stored, config_error) = match stored {
        Ok(stored) => (stored.unwrap_or_default(), None),
        Err(error) => (config::Stored::default(), Some(error)),
    };
    let effective = config::effective(&stored, &env.vars);
    let default_format = match config::value_of(&effective, "log.format") {
        Some("json") => LogFormat::Json,
        _ => LogFormat::Text,
    };
    (
        config::view_defaults(&effective),
        default_format,
        config_error,
    )
}

/// `--no-color` sets the parser's own output (help, usage errors), so it must be known before parsing.
/// `NO_COLOR` and a non-terminal stream are already handled by clap.
pub(crate) fn parse<I, T>(args: I) -> Result<Cli, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let mut command = Cli::command();
    if args.iter().any(|a| a == "--no-color") {
        command = command.color(clap::ColorChoice::Never);
    }
    let matches = command.try_get_matches_from(args)?;
    Cli::from_arg_matches(&matches)
}

pub(crate) struct Prepared {
    pub(crate) command: Option<Command>,
    pub(crate) no_gui: bool,
    pub(crate) quiet: bool,
    pub(crate) view: ViewDefaults,
    pub(crate) route: network::Route,
    pub(crate) fixture_reads: Option<Vec<bonk_hal::SourceRead>>,
}

pub(crate) fn opens_window(cli: &Cli, env: &Env) -> bool {
    !cli.no_gui
        && match cli.command {
            None => !env.windowless,
            Some(Command::Gui(_)) => true,
            Some(_) => false,
        }
}

/// `Err` carries the exit code.
fn parse_or_exit<I, T>(args: I) -> Result<Cli, u8>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    parse(args).map_err(|error| {
        // `print` picks the right stream: help and version on stdout, errors on stderr. A write failure
        // there must not hide the exit code.
        let _ = error.print();
        u8::try_from(error.exit_code()).unwrap_or(EXIT_USAGE)
    })
}

fn log_start(config_error: Option<&str>) {
    if let Some(error) = config_error {
        log::warn!(target: "bonk::cli", reason = error; "configuration unreadable, using defaults");
    }
    log::info!(
        target: "bonk::cli",
        version = env!("CARGO_PKG_VERSION"),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH;
        "start"
    );
}

/// `Err` carries the exit code.
pub(crate) fn prepare<I, T, E, L>(
    args: I,
    env: &Env,
    err: &mut E,
    install_log: L,
) -> Result<Prepared, u8>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
    E: Write,
    L: FnOnce(Settings) -> Result<(), String>,
{
    let cli = parse_or_exit(args)?;
    let stored = env.config_path.as_deref().map(config::load).transpose();
    let route = network::open_route(
        cli.global.proxy(),
        &stored,
        &env.vars,
        env.installs_route,
        opens_window(&cli, env),
    )
    .map_err(|(code, error)| report(err, code, error))?;
    let (view, default_format, config_error) = stored_settings(stored, env);
    let settings = Settings::from_args(&cli.log, env.bonk_log.as_deref(), default_format)
        .map_err(|error| report(err, Code::LogSettingInvalid, error))?;
    install_log(settings).map_err(|error| report(err, Code::LogUnusable, error))?;
    log_start(config_error.as_deref());
    let fixture_reads = fixture_reads(&cli, err)?;
    Ok(Prepared {
        quiet: cli.log.quiet(),
        no_gui: cli.no_gui,
        command: cli.command,
        view,
        route,
        fixture_reads,
    })
}
