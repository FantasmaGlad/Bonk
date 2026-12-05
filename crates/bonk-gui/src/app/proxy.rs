use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use bonk_net::Secret;
use bonk_ui::command::{
    config_reset_args, config_set_from_stdin_args, network_check_args, proxy_pause_args,
    proxy_unpause_args,
};

const KEY: &str = "proxy";

/// `bonk network check`: a draft route travels in the child's environment, readable by this user alone,
/// never in its arguments.
pub(super) fn test(program: &Path, route: Option<&Secret>) -> Result<Duration, String> {
    let mut command = Command::new(program);
    bonk_hal::console::hide_child_console(&mut command);
    command.args(network_check_args()).stdin(Stdio::null());
    if let Some(route) = route {
        command.env("BONK_PROXY", route.expose());
    }
    let started = Instant::now();
    let output = command
        .output()
        .map_err(|e| format!("{}: cannot start: {e}", program.display()))?;
    let elapsed = started.elapsed();
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|_| error_line(&output))?;
    if report["reached"].as_bool() == Some(true) {
        return Ok(elapsed);
    }
    Err(report["error"]
        .as_str()
        .map_or_else(|| error_line(&output), str::to_owned))
}

/// Through the command line, the configuration file's only owner; the address goes through standard input.
pub(super) fn save(program: &Path, route: Option<&Secret>) -> Result<(), String> {
    write_proxy(program, route)?;
    finished(program, run(program, proxy_unpause_args()))
}

pub(super) fn pause(program: &Path, paused: bool) -> Result<(), String> {
    finished(program, run(program, proxy_pause_args(paused)))
}

fn run(program: &Path, args: Vec<String>) -> std::io::Result<Output> {
    let mut command = Command::new(program);
    bonk_hal::console::hide_child_console(&mut command);
    command.args(args).stdin(Stdio::null()).output()
}

fn write_proxy(program: &Path, route: Option<&Secret>) -> Result<(), String> {
    let mut command = Command::new(program);
    bonk_hal::console::hide_child_console(&mut command);
    let Some(route) = route else {
        command.args(config_reset_args(KEY)).stdin(Stdio::null());
        return finished(program, command.output());
    };
    command
        .args(config_set_from_stdin_args(KEY))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| format!("{}: cannot start: {e}", program.display()))?;
    if let Some(mut input) = child.stdin.take() {
        input
            .write_all(route.expose().as_bytes())
            .and_then(|()| input.write_all(b"\n"))
            .map_err(|e| format!("setting not passed to the command line: {e}"))?;
    }
    finished(program, child.wait_with_output())
}

fn finished(program: &Path, output: std::io::Result<Output>) -> Result<(), String> {
    let output = output.map_err(|e| format!("{}: {e}", program.display()))?;
    if output.status.success() {
        Ok(())
    } else {
        log::warn!(target: "bonk::gui", key = KEY; "setting not saved");
        Err(error_line(&output))
    }
}

fn error_line(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    stderr
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("bonk: error: "))
        .map_or_else(|| output.status.to_string(), str::to_owned)
}
