use std::io::{BufRead, BufReader, Write};

use serde_json::{Value, json};

use super::*;

/// The helper served in a thread of this process, over a real pipe: it is both client and helper.
fn replies(disk: u32, requests: &[Value]) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let client = std::process::id();
    let name = format!(r"\\.\pipe\bonk-helper-test-{client}-{disk}");
    let mut pipe = create_pipe(&name)?;
    let helper = std::thread::spawn(move || serve(client, &name, disk));
    accept(&pipe, client)?;
    let mut reader = BufReader::new(pipe.try_clone()?);
    let mut replies = Vec::new();
    for request in requests {
        writeln!(pipe, "{request}")?;
        let mut line = String::new();
        reader.read_line(&mut line)?;
        replies.push(serde_json::from_str(&line)?);
    }
    drop((pipe, reader));
    helper.join().map_err(|_| "the helper panicked")??;
    Ok(replies)
}

#[test]
fn helper_serves_only_the_disk_it_was_started_for() -> Result<(), Box<dyn std::error::Error>> {
    let replies = replies(
        7,
        &[
            json!({"op": "open", "path": r"\\.\PhysicalDrive3", "access": "rw"}),
            json!({"op": "format", "path": r"\\.\PhysicalDrive3\Partition1", "fs": "fat32"}),
            json!({"op": "open", "path": r"\\.\PhysicalDrive70", "access": "ro"}),
            json!({"op": "open", "access": "rw"}),
            json!({"op": "none", "path": r"\\.\PhysicalDrive7"}),
            json!({"op": "none", "path": r"\\.\PhysicalDrive7\Partition2"}),
        ],
    )?;
    let errors: Vec<&str> = replies
        .iter()
        .map(|reply| reply["error"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        errors,
        [
            r"\\.\PhysicalDrive3: this helper only serves disk 7",
            r"\\.\PhysicalDrive3\Partition1: this helper only serves disk 7",
            r"\\.\PhysicalDrive70: this helper only serves disk 7",
            "no path",
            "unknown request: none",
            "unknown request: none",
        ]
    );
    Ok(())
}
