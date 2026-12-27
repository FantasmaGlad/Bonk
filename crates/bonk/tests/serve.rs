// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};

use serde_json::{Value, json};

mod support;

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: std::io::Lines<BufReader<std::process::ChildStdout>>,
}

impl Client {
    fn start() -> Result<Self, std::io::Error> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bonk"))
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take();
        let lines =
            BufReader::new(child.stdout.take().ok_or(std::io::ErrorKind::BrokenPipe)?).lines();
        Ok(Self {
            child,
            stdin,
            lines,
        })
    }

    fn next(&mut self) -> Result<Value, Box<dyn std::error::Error>> {
        let line = self.lines.next().ok_or("the service stopped")??;
        Ok(serde_json::from_str(&line)?)
    }

    fn send(&mut self, request: &Value) -> TestResult {
        let stdin = self.stdin.as_mut().ok_or("input closed")?;
        writeln!(stdin, "{request}")?;
        stdin.flush()?;
        Ok(())
    }

    fn call(
        &mut self,
        id: u64,
        method: &str,
        params: &Value,
    ) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
        self.send(&json!({"id": id, "method": method, "params": params}))?;
        let mut messages = Vec::new();
        loop {
            let message = self.next()?;
            let done = message["id"] == id;
            messages.push(message);
            if done {
                return Ok(messages);
            }
        }
    }

    fn close(mut self) -> Result<Option<i32>, std::io::Error> {
        self.stdin = None;
        Ok(self.child.wait()?.code())
    }
}

#[test]
fn service_answers_and_stops_when_input_closes() -> TestResult {
    let mut client = Client::start()?;
    let ready = client.next()?;
    assert_eq!(ready["event"], "ready");
    assert_eq!(ready["protocol"], 1);
    let pong = client.call(1, "ping", &json!({}))?;
    assert_eq!(pong.last().ok_or("response")?["result"]["pong"], true);
    let methods = client.call(2, "methods", &json!({}))?;
    assert!(
        methods.last().ok_or("response")?["result"]
            .as_array()
            .is_some_and(|m| m.len() >= 19)
    );
    let unknown = client.call(3, "nonexistent", &json!({}))?;
    assert_eq!(unknown.last().ok_or("response")?["error"]["code"], "E6001");
    let still = client.call(4, "ping", &json!({}))?;
    assert_eq!(still.last().ok_or("response")?["result"]["pong"], true);
    assert_eq!(client.close()?, Some(0));
    Ok(())
}

fn verification(target: &std::path::Path, source: &std::path::Path) -> serde_json::Value {
    json!({"target": target.display().to_string(), "simulate": true, "source": source.display().to_string()})
}

#[test]
fn simulated_write_through_the_service() -> TestResult {
    let dir = std::env::temp_dir().join(format!("bonk-serve-e2e-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let (source, target) = (dir.join("src.img"), dir.join("out.img"));
    let data: Vec<u8> = (0..(5 << 20)).map(|i| (i * 3 % 251) as u8).collect();
    fs::write(&source, &data)?;

    let mut client = Client::start()?;
    client.next()?; // ready
    let params = json!({
        "target": target.display().to_string(), "simulate": true, "size": 6 << 20,
        "source": source.display().to_string(), "yes": true, "mode": "raw",
    });
    let messages = client.call(10, "disk.write", &params)?;
    let (response, events) = messages.split_last().ok_or("messages")?;
    assert_eq!(response["result"]["event"], "result");
    assert_eq!(response["result"]["write"]["bytes"], data.len());
    assert_eq!(events[0]["event"], "job_started");
    assert!(events.iter().filter(|e| e["event"] == "progress").count() >= 4);
    assert_eq!(&fs::read(&target)?[..data.len()], data.as_slice());

    let ok = client.call(11, "disk.verify", &verification(&target, &source))?;
    assert_eq!(ok.last().ok_or("response")?["result"]["event"], "result");
    let mut damaged = fs::read(&target)?;
    damaged[777] ^= 1;
    fs::write(&target, damaged)?;
    let ko = client.call(12, "disk.verify", &verification(&target, &source))?;
    let error = &ko.last().ok_or("response")?["error"];
    assert_eq!(
        (error["code"].as_str(), error["exit_code"].as_u64()),
        (Some("E4002"), Some(4)),
        "{error}"
    );

    let without_yes = client.call(
        13,
        "disk.write",
        &json!({"target": "any-disk", "source": source.display().to_string()}),
    )?;
    assert!(without_yes.last().ok_or("response")?["error"]["code"].is_string());
    assert_eq!(client.close()?, Some(0));
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn chained_operations_without_waiting_are_never_refused() -> TestResult {
    let dir = std::env::temp_dir().join(format!("bonk-serve-chain-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let (source, target) = (dir.join("src.img"), dir.join("out.img"));
    fs::write(&source, vec![7u8; 4096])?;
    let params = json!({
        "target": target.display().to_string(), "simulate": true, "size": 8192,
        "source": source.display().to_string(), "yes": true, "mode": "raw",
    });
    let mut client = Client::start()?;
    client.next()?; // ready
    let written = client.call(1, "disk.write", &params)?;
    assert_eq!(
        written.last().ok_or("response")?["result"]["event"],
        "result"
    );
    for id in 2..200 {
        let response = client.call(id, "disk.verify", &params)?;
        let last = response.last().ok_or("response")?;
        assert_eq!(last["result"]["event"], "result", "request {id}: {last}");
    }
    assert_eq!(client.close()?, Some(0));
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn service_describes_its_messages_with_schemas() -> TestResult {
    for name in ["serve-request", "serve-response"] {
        let output = Command::new(env!("CARGO_BIN_EXE_bonk"))
            .args(["schema", name])
            .output()?;
        support::assert_code(&output, 0);
        let schema: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(schema["type"], "object", "{name}");
    }
    Ok(())
}
