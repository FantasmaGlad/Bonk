// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "../support/mod.rs"]
mod support;

use support::Scratch;

mod gpt;
mod hash;
mod refusals;
mod simulate;
mod trace;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn bonk(args: &[&str]) -> Result<Output, std::io::Error> {
    Command::new(env!("CARGO_BIN_EXE_bonk")).args(args).output()
}

fn image(len: usize) -> Vec<u8> {
    let mut data: Vec<u8> = (0..len).map(|i| (i * 7 % 253) as u8).collect();
    if len >= 512 {
        data[446..510].fill(0);
        data[510] = 0x55;
        data[511] = 0xAA;
    }
    data
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn file_path(p: &Path) -> String {
    p.display().to_string()
}
