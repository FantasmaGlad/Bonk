// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Read};
use std::process::{Child, ChildStderr, ChildStdout, Command, Output, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use bonk_net::Leaving;

#[derive(Debug, Clone, Default)]
pub(crate) struct Exits(Arc<Mutex<Vec<Open>>>);

type Open = (Leaving, Weak<Exit>);

#[derive(Debug, Default)]
pub(crate) struct Exit(Mutex<State>);

#[derive(Debug, Default)]
enum State {
    #[default]
    Waiting,
    Running(Child),
    Stopped,
}

type Pipes = (Option<ChildStdout>, Option<ChildStderr>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn all_of(pipe: Option<impl Read>) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    pipe.map_or(Ok(0), |mut pipe| pipe.read_to_end(&mut bytes))?;
    Ok(bytes)
}

impl Exits {
    pub(crate) fn open(&self, how: Leaving) -> Arc<Exit> {
        let exit = Arc::new(Exit::default());
        let mut alive = lock(&self.0);
        alive.retain(|(_, other)| other.strong_count() > 0);
        alive.push((how, Arc::downgrade(&exit)));
        exit
    }

    pub(crate) fn leaving(&self) -> Leaving {
        lock(&self.0)
            .iter()
            .filter(|(_, exit)| exit.strong_count() > 0)
            .map(|(how, _)| *how)
            .max()
            .unwrap_or_default()
    }

    pub(crate) fn stop(&self, from: Leaving) {
        let alive: Vec<Arc<Exit>> = lock(&self.0)
            .iter()
            .filter(|(how, _)| *how >= from)
            .filter_map(|(_, exit)| exit.upgrade())
            .collect();
        for exit in alive {
            exit.stop();
        }
    }
}

impl Exit {
    pub(crate) fn output(&self, command: &mut Command) -> io::Result<Option<Output>> {
        let Some((stdout, stderr)) = self.start(command)? else {
            return Ok(None);
        };
        let errors = std::thread::spawn(move || all_of(stderr));
        let stdout = all_of(stdout);
        let stderr = errors.join().unwrap_or_else(|_| Ok(Vec::new()));
        let State::Running(child) = &mut *lock(&self.0) else {
            return Ok(None);
        };
        Ok(Some(Output {
            status: child.wait()?,
            stdout: stdout?,
            stderr: stderr?,
        }))
    }

    fn start(&self, command: &mut Command) -> io::Result<Option<Pipes>> {
        let mut state = lock(&self.0);
        if matches!(*state, State::Stopped) {
            return Ok(None);
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pipes = (child.stdout.take(), child.stderr.take());
        *state = State::Running(child);
        Ok(Some(pipes))
    }

    fn stop(&self) {
        let mut state = lock(&self.0);
        if let State::Running(child) = &mut *state
            && let Err(error) = child.kill().and_then(|()| child.wait())
        {
            log::warn!(target: "bonk::gui", error:% = error; "network read not stopped");
        }
        *state = State::Stopped;
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn an_exit_counts_from_its_request_to_the_end_of_its_process() -> io::Result<()> {
        let exits = Exits::default();
        assert_eq!(exits.leaving(), Leaving::Nothing);
        let exit = exits.open(Leaving::ThroughTor);
        assert_eq!(
            exits.leaving(),
            Leaving::ThroughTor,
            "before the process starts"
        );
        let output = exit
            .output(&mut shell("echo out; echo err >&2; exit 3"))?
            .ok_or(io::ErrorKind::Interrupted)?;
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(
            (&output.stdout[..], &output.stderr[..]),
            (&b"out\n"[..], &b"err\n"[..])
        );
        drop(exit);
        assert_eq!(exits.leaving(), Leaving::Nothing);
        Ok(())
    }

    fn runs(exit: &Exit) -> bool {
        matches!(*lock(&exit.0), State::Running(_))
    }

    #[test]
    fn a_stop_ends_the_running_process_and_forbids_the_waiting_one() -> io::Result<()> {
        let exits = Exits::default();
        let (running, waiting) = (
            exits.open(Leaving::OutsideTor),
            exits.open(Leaving::OutsideTor),
        );
        let through_tor = exits.open(Leaving::ThroughTor);
        let started = Instant::now();
        let ended = std::thread::scope(|scope| {
            let reading = scope.spawn(|| running.output(&mut shell("exec sleep 60")));
            while !runs(&running) {
                std::thread::yield_now();
            }
            exits.stop(Leaving::OutsideTor);
            reading.join()
        });
        let ended = ended.map_err(|_| io::Error::other("the reader panicked"))??;
        assert!(ended.is_none(), "{ended:?}");
        assert!(started.elapsed() < Duration::from_secs(50));
        assert!(waiting.output(&mut shell("exit 0"))?.is_none());
        drop((running, waiting));
        assert!(through_tor.output(&mut shell("exit 0"))?.is_some());
        drop(through_tor);
        assert_eq!(exits.leaving(), Leaving::Nothing);
        Ok(())
    }
}
