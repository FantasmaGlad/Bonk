// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

#[cfg(test)]
use bonk_ui::event::write_args;
pub(crate) use bonk_ui::event::{Event, Outcome, parse_failure, parse_line};
use iced::futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

pub(crate) fn spawn(program: &Path, args: &[String]) -> UnboundedReceiver<Event> {
    let (sender, receiver) = unbounded();
    let (program, args) = (program.to_path_buf(), args.to_vec());
    std::thread::spawn(move || {
        let failed = |message: String| {
            let _ = sender.unbounded_send(Event::Finished(Outcome::Failed {
                code: None,
                message,
            }));
        };
        let mut command = Command::new(&program);
        bonk_hal::console::hide_child_console(&mut command);
        let mut child = match command
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                return failed(format!("{}: cannot start: {e}", program.display()));
            }
        };
        let _ = sender.unbounded_send(Event::Started(child.id()));
        let stderr_reader = child.stderr.take().map(|mut pipe| {
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = pipe.read_to_string(&mut text);
                text
            })
        });
        let result = child
            .stdout
            .take()
            .and_then(|stdout| relay(stdout, &sender));
        let status = child.wait();
        let stderr = stderr_reader
            .and_then(|t| t.join().ok())
            .unwrap_or_default();
        let outcome = match (&status, result) {
            (Ok(s), Some(done)) if s.success() => done,
            (Ok(s), _) => parse_failure(&stderr, &s.to_string()),
            (Err(e), _) => parse_failure(&stderr, &e.to_string()),
        };
        let _ = sender.unbounded_send(Event::Finished(outcome));
    });
    receiver
}

fn relay(stdout: impl Read, sender: &UnboundedSender<Event>) -> Option<Outcome> {
    let mut result = None;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        match parse_line(&line) {
            Some(Event::Finished(outcome)) => result = Some(outcome),
            Some(event) => {
                let _ = sender.unbounded_send(event);
            }
            None => {}
        }
    }
    result
}

const STOP_TRIES: u32 = if cfg!(windows) { 100 } else { 1 };
const STOP_PAUSE: Duration = Duration::from_millis(100);

pub(crate) fn cancel(pid: u32) -> bool {
    for attempt in 1..=STOP_TRIES {
        match bonk_hal::interrupt::stop_process(pid) {
            Ok(()) => return true,
            Err(error) if attempt == STOP_TRIES => {
                log::warn!(target: "bonk::gui", pid = pid, error = error.to_string().as_str(); "write process not stopped");
            }
            Err(_) => std::thread::sleep(STOP_PAUSE),
        }
    }
    false
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    #[cfg(unix)]
    use iced::futures::StreamExt;

    use bonk_core::write::Phase;
    use bonk_ui::command::{ViewOptions, WriteView};

    use super::*;

    #[test]
    fn command_arguments() {
        assert_eq!(
            write_args(
                "usb-a",
                WriteView::image("/tmp/x.img"),
                ViewOptions::default(),
                None
            ),
            [
                "write",
                "usb-a",
                "/tmp/x.img",
                "--yes",
                "--progress",
                "json"
            ]
        );
        let options = ViewOptions {
            show_internal: true,
            allow_virtual: true,
            show_all: true,
            offline: false,
            incognito: false,
            notify: false,
        };
        let args = write_args(
            "usb-a",
            WriteView {
                force: true,
                ..WriteView::image("x")
            },
            options,
            Some("socks5h://t"),
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--proxy", "socks5h://t"])
        );
        assert!(
            args.contains(&"--show-internal".to_owned())
                && args.contains(&"--allow-virtual".to_owned())
        );
        assert!(args.contains(&"--force".to_owned()));
        assert!(!args.contains(&"--all".to_owned()));
    }

    #[test]
    fn progress_and_result_lines() {
        let progress = r#"{"event":"progress","schema_version":1,"phase":"write","bytes_done":1048576,"bytes_total":4194304,"bytes_per_second":1e7,"elapsed_ms":100}"#;
        assert_eq!(
            parse_line(progress),
            Some(Event::Progress {
                phase: Phase::Write,
                done: 1_048_576,
                total: Some(4_194_304),
                rate: 1e7,
                copy: None,
            })
        );
        let unknown_total = r#"{"event":"progress","phase":"verify","bytes_done":5,"bytes_total":null,"bytes_per_second":0.0}"#;
        assert!(matches!(
            parse_line(unknown_total),
            Some(Event::Progress { total: None, .. })
        ));
        let result = r#"{"event":"result","write":{"bytes":4194304},"verify":{"bytes":4194304},"gpt_repair":null}"#;
        assert_eq!(
            parse_line(result),
            Some(Event::Finished(Outcome::Done {
                bytes: 4_194_304,
                verified: true,
                cache_kept: false,
                gpt_repaired: false,
                secure_boot: None,
                bios_boot: false,
                boots: false,
            }))
        );
        assert_eq!(parse_line("not json"), None);
        assert_eq!(parse_line(r#"{"event":"plan"}"#), None);
        assert_eq!(parse_line(r#"{"event":"progress"}"#), None);
    }

    #[test]
    fn failure_from_the_error_output() {
        let stderr =
            "2026-10-29T10:00:00.000Z WARN cli something\nbonk: error: disk not found: x [E1003]\n";
        assert_eq!(
            parse_failure(stderr, "exit status: 1"),
            Outcome::Failed {
                code: Some("E1003".into()),
                message: "disk not found: x".into()
            }
        );
        assert_eq!(
            parse_failure("bonk: error: no code\n", "exit status: 1"),
            Outcome::Failed {
                code: None,
                message: "no code".into()
            }
        );
        let silent = parse_failure("", "signal: 9");
        assert!(
            matches!(&silent, Outcome::Failed { code: Some(code), message } if code == "E4001" && message.contains("signal: 9"))
        );
    }

    #[test]
    fn error_event_gives_its_code_and_an_unknown_phase_is_ignored() {
        let line = r#"{"event":"error","code":"E3005","message":"wrong hash"}"#;
        assert_eq!(
            parse_line(line),
            Some(Event::Finished(Outcome::Failed {
                code: Some("E3005".into()),
                message: "wrong hash".into(),
            }))
        );
        let download = r#"{"event":"progress","phase":"download","bytes_done":1,"bytes_total":2,"bytes_per_second":1.0}"#;
        assert!(matches!(
            parse_line(download),
            Some(Event::Progress {
                phase: Phase::Download,
                ..
            })
        ));
        let unknown = r#"{"event":"progress","phase":"later","bytes_done":1,"bytes_total":2}"#;
        assert_eq!(parse_line(unknown), None);
    }

    #[cfg(unix)]
    async fn collect(script: &str) -> Vec<Event> {
        spawn(Path::new("/bin/sh"), &["-c".to_owned(), script.to_owned()])
            .collect()
            .await
    }

    #[cfg(unix)]
    #[test]
    fn process_succeeding() {
        let script = r#"echo '{"event":"progress","phase":"write","bytes_done":10,"bytes_total":20,"bytes_per_second":1.0}'; echo '{"event":"result","write":{"bytes":20},"verify":{"bytes":20},"gpt_repair":{"actions":[]}}'"#;
        let events = iced::futures::executor::block_on(collect(script));
        assert!(matches!(events[0], Event::Started(_)));
        assert!(matches!(events[1], Event::Progress { done: 10, .. }));
        assert_eq!(
            events.last(),
            Some(&Event::Finished(Outcome::Done {
                bytes: 20,
                verified: true,
                cache_kept: false,
                gpt_repaired: true,
                secure_boot: None,
                bios_boot: false,
                boots: false,
            }))
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Finished(_)))
                .count(),
            1
        );
    }

    #[cfg(unix)]
    #[test]
    fn process_failing_with_its_code() {
        let events = iced::futures::executor::block_on(collect(
            "echo 'bonk: error: target refused [E2001]' >&2; exit 3",
        ));
        assert_eq!(
            events.last(),
            Some(&Event::Finished(Outcome::Failed {
                code: Some("E2001".into()),
                message: "target refused".into()
            }))
        );
        let events = iced::futures::executor::block_on(collect(
            r#"echo '{"event":"result","write":{"bytes":1}}'; echo 'bonk: error: afterwards [E4001]' >&2; exit 1"#,
        ));
        assert!(matches!(
            events.last(),
            Some(Event::Finished(Outcome::Failed { .. }))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn program_not_found_and_cancel() {
        let events = iced::futures::executor::block_on(async {
            spawn(Path::new("/does/not/exist"), &[])
                .collect::<Vec<_>>()
                .await
        });
        assert!(
            matches!(events.as_slice(), [Event::Finished(Outcome::Failed { message, .. })] if message.contains("cannot start"))
        );
        let mut stream = spawn(
            Path::new("/bin/sh"),
            &["-c".to_owned(), "sleep 30".to_owned()],
        );
        let pid = iced::futures::executor::block_on(async {
            match stream.next().await {
                Some(Event::Started(pid)) => Some(pid),
                _ => None,
            }
        })
        .expect("the process starts");
        assert!(cancel(pid));
        let end = iced::futures::executor::block_on(stream.collect::<Vec<_>>());
        assert!(matches!(
            end.last(),
            Some(Event::Finished(Outcome::Failed { .. }))
        ));
    }
}
