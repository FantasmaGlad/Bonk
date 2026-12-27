use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs, io};

fn embed() -> io::Result<()> {
    let notices = match env::var_os("BONK_NOTICES").map(PathBuf::from) {
        Some(path) => {
            println!("cargo:rerun-if-changed={}", path.display());
            fs::read_to_string(path)?
        }
        None => String::new(),
    };
    let folder = PathBuf::from(env::var_os("OUT_DIR").unwrap_or_default());
    fs::write(folder.join("notices.txt"), notices)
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
