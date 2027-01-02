// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs::{self, File, TryLockError};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use super::verify::{is_signed, parse, verify};
use super::{Catalog, CatalogError, MANIFEST, SIGNATURE, Trust};

const COPY: &str = "catalog.signed";
const LOCK: &str = "catalog.lock";
const SEEN_BY_0_1_17: &str = "seen";
const LOCK_WAIT: Duration = Duration::from_secs(2);
const LOCK_RETRY: Duration = Duration::from_millis(5);
const SIGNATURE_LEN: usize = 64;
const PARTIAL: &str = "part";
const ABANDONED: Duration = Duration::from_secs(24 * 60 * 60);

pub(super) struct Pair {
    pub(super) manifest: Vec<u8>,
    pub(super) signature: Vec<u8>,
}

fn read(dir: &Path) -> io::Result<Pair> {
    let mut signature = fs::read(dir.join(COPY))?;
    if signature.len() < SIGNATURE_LEN {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let manifest = signature.split_off(SIGNATURE_LEN);
    Ok(Pair {
        manifest,
        signature,
    })
}

fn read_from_0_1_17(dir: &Path) -> io::Result<Pair> {
    Ok(Pair {
        manifest: fs::read(dir.join(MANIFEST))?,
        signature: fs::read(dir.join(SIGNATURE))?,
    })
}

fn newest_last(dir: &Path) -> [io::Result<Pair>; 2] {
    let former = read_from_0_1_17(dir);
    [former, read(dir)]
}

pub(super) fn sequence(dir: &Path, keys: &[[u8; 32]]) -> u64 {
    let former = fs::read_to_string(dir.join(SEEN_BY_0_1_17))
        .ok()
        .and_then(|text| text.trim().parse().ok());
    newest_last(dir)
        .into_iter()
        .flatten()
        .filter(|kept| is_signed(&kept.manifest, &kept.signature, keys))
        .filter_map(|kept| parse(&kept.manifest).ok())
        .map(|catalog| catalog.sequence)
        .chain(former)
        .max()
        .unwrap_or(0)
}

pub(super) fn open(dir: &Path, trust: &Trust<'_>) -> Result<Catalog, CatalogError> {
    let [former, kept] = newest_last(dir).map(|pair| {
        pair.map_err(|error| CatalogError::Unavailable(format!("{}: {error}", dir.display())))
            .and_then(|pair| verify(&pair.manifest, &pair.signature, trust))
    });
    match (kept, former) {
        (Ok(catalog), _) | (Err(_), Ok(catalog)) => Ok(catalog),
        (Err(CatalogError::Unavailable(_)), Err(error)) | (Err(error), Err(_)) => Err(error),
    }
}

pub(super) fn keep(dir: &Path, keys: &[[u8; 32]], received: u64, pair: &Pair) -> io::Result<bool> {
    fs::create_dir_all(dir)?;
    let _alone = alone(dir)?;
    if sequence(dir, keys) > received {
        return Ok(false);
    }
    let bytes = [pair.signature.as_slice(), &pair.manifest].concat();
    swap(&dir.join(COPY), |partial| {
        let mut file = File::create(partial)?;
        file.write_all(&bytes)?;
        file.sync_all()
    })?;
    if let Err(error) = File::open(dir).and_then(|dir| dir.sync_all()) {
        log::debug!(target: "bonk::catalog", error:% = error; "this system does not sync a directory");
    }
    forget_0_1_17(dir);
    sweep(dir);
    Ok(true)
}

fn alone(dir: &Path) -> io::Result<Option<File>> {
    let unlocked = |error: io::Error| {
        log::warn!(target: "bonk::catalog", error:% = error; "catalog copy written without a lock between processes");
        Ok(None)
    };
    let mut options = File::options();
    let file = match options
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(LOCK))
    {
        Ok(file) => file,
        Err(error) => return unlocked(error),
    };
    let asked = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::Error(error)) => return unlocked(error),
            Err(TryLockError::WouldBlock) if asked.elapsed() < LOCK_WAIT => {
                std::thread::sleep(LOCK_RETRY);
            }
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "another process keeps the copy locked",
                ));
            }
        }
    }
}

fn forget_0_1_17(dir: &Path) {
    for name in [MANIFEST, SIGNATURE, SEEN_BY_0_1_17] {
        match fs::remove_file(dir.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                log::warn!(target: "bonk::catalog", file = name, error:% = error; "former catalog copy not removed");
            }
            _ => {}
        }
    }
}

fn sweep(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            sweep(&path);
        } else if path.extension().is_some_and(|end| end == PARTIAL) && is_abandoned(&entry) {
            let _ = fs::remove_file(&path);
        }
    }
}

fn is_abandoned(partial: &fs::DirEntry) -> bool {
    partial
        .metadata()
        .and_then(|facts| facts.modified())
        .is_ok_and(|written| written.elapsed().is_ok_and(|age| age > ABANDONED))
}

pub(crate) fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    swap(path, |partial| fs::write(partial, bytes))
}

fn swap(path: &Path, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let partial = path.with_extension(format!("{}-{number}.{PARTIAL}", std::process::id()));
    write(&partial)
        .and_then(|()| fs::rename(&partial, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&partial);
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writers_of_one_file_never_share_a_provisional_name() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("bonk-replace-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let path = dir.join("logo.png");
        let contents = [vec![1; 1 << 16], vec![2; 1 << 10]];
        std::thread::scope(|scope| {
            let writers: Vec<_> = contents
                .iter()
                .map(|bytes| {
                    let path = &path;
                    scope.spawn(move || (0..200).try_for_each(|_| replace(path, bytes)))
                })
                .collect();
            for writer in writers {
                writer.join().map_err(|_| io::Error::other("panic"))??;
                assert!(contents.contains(&fs::read(&path)?));
            }
            io::Result::Ok(())
        })?;
        assert_eq!(fs::read_dir(&dir)?.count(), 1);
        fs::remove_dir_all(&dir)
    }
}
