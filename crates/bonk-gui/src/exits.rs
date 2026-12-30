// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Read};
use std::process::{Child, ChildStderr, ChildStdout, Command, Output, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

#[derive(Debug, Clone, Default)]
pub(crate) struct Exits(Arc<Mutex<Vec<Weak<Exit>>>>);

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
    pub(crate) fn open(&self) -> Arc<Exit> {
        let exit = Arc::new(Exit::default());
        let mut alive = lock(&self.0);
        alive.retain(|other| other.strong_count() > 0);
        alive.push(Arc::downgrade(&exit));
        exit
    }

    pub(crate) fn any(&self) -> bool {
        lock(&self.0).iter().any(|exit| exit.strong_count() > 0)
    }

    pub(crate) fn stop(&self) {
        let alive: Vec<Arc<Exit>> = lock(&self.0).iter().filter_map(Weak::upgrade).collect();
        for exit in alive {
            exit.stop();
        }
    }
}

impl Exit {
    pub(crate) fn output(&self, command: &mut Command) -> io::Result<Output> {
        let (stdout, stderr) = self.start(command)?;
        let errors = std::thread::spawn(move || all_of(stderr));
        let stdout = all_of(stdout);
        let stderr = errors.join().unwrap_or_else(|_| Ok(Vec::new()));
        let State::Running(child) = &mut *lock(&self.0) else {
            return Err(io::ErrorKind::Interrupted.into());
        };
        Ok(Output {
            status: child.wait()?,
            stdout: stdout?,
            stderr: stderr?,
        })
    }

    fn start(&self, command: &mut Command) -> io::Result<Pipes> {
        let mut state = lock(&self.0);
        if matches!(*state, State::Stopped) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pipes = (child.stdout.take(), child.stderr.take());
        *state = State::Running(child);
        Ok(pipes)
    }

    fn stop(&self) {
        let mut state = lock(&self.0);
        match &mut *state {
            State::Running(child) => {
                if let Err(error) = child.kill().and_then(|()| child.wait()) {
                    log::warn!(target: "bonk::gui", error:% = error; "connection outside Tor not stopped");
                }
            }
            state => *state = State::Stopped,
        }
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
        assert!(!exits.any());
        let exit = exits.open();
        assert!(exits.any(), "before the process starts");
        let output = exit.output(&mut shell("echo out; echo err >&2; exit 3"))?;
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(
            (&output.stdout[..], &output.stderr[..]),
            (&b"out\n"[..], &b"err\n"[..])
        );
        drop(exit);
        assert!(!exits.any());
        Ok(())
    }

    fn runs(exit: &Exit) -> bool {
        matches!(*lock(&exit.0), State::Running(_))
    }

    #[test]
    fn a_stop_ends_the_running_process_and_forbids_the_waiting_one() -> io::Result<()> {
        let exits = Exits::default();
        let (running, waiting) = (exits.open(), exits.open());
        let started = Instant::now();
        let ended = std::thread::scope(|scope| {
            let reading = scope.spawn(|| running.output(&mut shell("exec sleep 60")));
            while !runs(&running) {
                std::thread::yield_now();
            }
            exits.stop();
            reading.join()
        });
        let ended = ended.map_err(|_| io::Error::other("the reader panicked"))??;
        assert!(!ended.status.success());
        assert!(started.elapsed() < Duration::from_secs(50));
        assert!(waiting.output(&mut shell("exit 0")).is_err());
        drop((running, waiting));
        assert!(!exits.any());
        Ok(())
    }
}
