// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs};

use flate2::Compression;
use flate2::write::GzEncoder;

fn embed() -> io::Result<()> {
    let notices = match env::var_os("BONK_NOTICES").map(PathBuf::from) {
        Some(path) => {
            println!("cargo:rerun-if-changed={}", path.display());
            fs::read(path)?
        }
        None => Vec::new(),
    };
    let folder = PathBuf::from(env::var_os("OUT_DIR").unwrap_or_default());
    let file = fs::File::create(folder.join("notices.txt.gz"))?;
    let mut packed = GzEncoder::new(file, Compression::best());
    packed.write_all(&notices)?;
    packed.finish()?.flush()
}

fn main() -> ExitCode {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=BONK_NOTICES");
    match embed() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            println!("cargo:warning=BONK_NOTICES: {error}");
            ExitCode::FAILURE
        }
    }
}
