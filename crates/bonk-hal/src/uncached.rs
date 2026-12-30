// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

pub fn create_new(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new().write(true).create_new(true).open(path)?;
    #[cfg(target_os = "macos")]
    warn_if_kept(imp::skip_cache(&file));
    Ok(file)
}

pub fn open(path: &Path) -> io::Result<impl io::Read + use<>> {
    imp::open(path)
}

#[cfg(unix)]
fn warn_if_kept(dropped: io::Result<()>) {
    if let Err(error) = dropped {
        log::warn!(target: "bonk_hal::image", error = error.to_string().as_str(); "cache not dropped: the read-back may read cached data");
    }
}

#[cfg(unix)]
mod imp {
    use std::os::fd::AsRawFd;

    use super::{File, Path, io, warn_if_kept};

    pub(super) fn open(path: &Path) -> io::Result<File> {
        let file = File::open(path)?;
        warn_if_kept(skip_cache(&file));
        Ok(file)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn skip_cache(file: &File) -> io::Result<()> {
        // SAFETY: the descriptor belongs to `file`, open for the whole call.
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_NOCACHE, 1) } == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn skip_cache(file: &File) -> io::Result<()> {
        // SAFETY: the descriptor belongs to `file`, open for the whole call.
        let code =
            unsafe { libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
        match code {
            0 => Ok(()),
            code => Err(io::Error::from_raw_os_error(code)),
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;

    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_NO_BUFFERING;

    use super::{File, OpenOptions, Path, io};

    const ALIGN: usize = 4096;
    const CHUNK: usize = 1 << 20;

    pub(super) struct Unbuffered {
        file: File,
        storage: Vec<u8>,
        at: usize,
        end: usize,
    }

    pub(super) fn open(path: &Path) -> io::Result<Unbuffered> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_NO_BUFFERING)
            .open(path)?;
        Ok(Unbuffered {
            file,
            storage: vec![0; CHUNK + ALIGN],
            at: 0,
            end: 0,
        })
    }

    impl Read for Unbuffered {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let start = self.storage.as_ptr().align_offset(ALIGN);
            let aligned = &mut self.storage[start..start + CHUNK];
            if self.at == self.end {
                (self.at, self.end) = (0, self.file.read(aligned)?);
            }
            let n = buf.len().min(self.end - self.at);
            buf[..n].copy_from_slice(&aligned[self.at..self.at + n]);
            self.at += n;
            Ok(n)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::path::PathBuf;

    use super::*;

    fn beside_the_test(name: &str) -> io::Result<PathBuf> {
        let folder = std::env::current_exe()?;
        let folder = folder.parent().unwrap_or_else(|| Path::new("."));
        Ok(folder.join(format!("bonk-uncached-{}-{name}", std::process::id())))
    }

    #[test]
    fn a_file_reads_back_whole_whatever_its_length() -> io::Result<()> {
        for length in [0usize, 1, 4096, (1 << 20) + 7] {
            let path = beside_the_test(&format!("whole-{length}"))?;
            let data: Vec<u8> = (0..length).map(|i| (i % 251) as u8).collect();
            let mut file = create_new(&path)?;
            file.write_all(&data)?;
            file.sync_all()?;
            drop(file);
            assert!(create_new(&path).is_err(), "a file is never replaced");
            let mut back = Vec::new();
            open(&path)?.read_to_end(&mut back)?;
            std::fs::remove_file(&path)?;
            assert!(back == data, "{length}");
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn cached_pages(path: &Path, length: usize) -> io::Result<usize> {
        use std::os::fd::AsRawFd;

        let file = File::open(path)?;
        let mut pages = vec![0u8; length.div_ceil(4096)];
        // SAFETY: the mapping covers `length` bytes of the open file and is unmapped below; `pages` holds one
        // byte per page of at least 4096 bytes.
        unsafe {
            let map = libc::mmap(
                std::ptr::null_mut(),
                length,
                libc::PROT_READ,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            );
            if map == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            let asked = libc::mincore(map, length, pages.as_mut_ptr().cast());
            libc::munmap(map, length);
            if asked != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(pages.iter().filter(|page| *page & 1 != 0).count())
    }

    #[cfg(target_os = "linux")]
    fn lives_in_memory(path: &Path) -> io::Result<bool> {
        use std::os::fd::AsRawFd;

        const TMPFS: i64 = 0x0102_1994;
        let file = File::open(path)?;
        // SAFETY: plain struct filled by the call; the descriptor is open for the whole call.
        let kind = unsafe {
            let mut stat: libc::statfs = std::mem::zeroed();
            if libc::fstatfs(file.as_raw_fd(), &raw mut stat) != 0 {
                return Err(io::Error::last_os_error());
            }
            stat.f_type as i64
        };
        Ok(kind == TMPFS)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_just_written_is_read_from_its_drive() -> io::Result<()> {
        let path = beside_the_test("dropped")?;
        let length = 1 << 20;
        let mut file = create_new(&path)?;
        file.write_all(&vec![7; length])?;
        file.sync_all()?;
        let kept = cached_pages(&path, length)?;
        let in_memory = lives_in_memory(&path)?;
        let _reader = open(&path)?;
        let left = cached_pages(&path, length)?;
        std::fs::remove_file(&path)?;
        assert!(kept > 0, "nothing was cached: the test proves nothing");
        assert!(in_memory || left == 0, "{left} of {kept} pages left");
        Ok(())
    }
}
