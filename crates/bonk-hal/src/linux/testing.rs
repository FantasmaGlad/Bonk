// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::error::Error;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::LinuxRoots;

pub struct FakeRoot {
    base: PathBuf,
}

impl FakeRoot {
    pub fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("bonk-{name}-{}-{n}", std::process::id()));
        let root = Self { base };
        root.put("proc/self/mountinfo", "")?;
        root.put(
            "proc/swaps",
            "Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n",
        )?;
        for dir in ["run/udev/data", "sys/block", "dev"] {
            fs::create_dir_all(root.base.join(dir))?;
        }
        Ok(root)
    }

    #[must_use]
    pub fn base(&self) -> &Path {
        &self.base
    }

    #[must_use]
    pub fn roots(&self) -> LinuxRoots {
        LinuxRoots::under(&self.base)
    }

    pub fn put(&self, rel: &str, content: &str) -> Result<(), Box<dyn Error>> {
        let path = self.base.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, content)?;
        Ok(())
    }

    pub fn disk(
        &self,
        name: &str,
        device_path: &str,
        devnum: &str,
        sectors: u64,
        extra: &[(&str, &str)],
    ) -> Result<(), Box<dyn Error>> {
        let dir = format!("sys/{device_path}");
        self.put(&format!("{dir}/dev"), &format!("{devnum}\n"))?;
        self.put(&format!("{dir}/size"), &format!("{sectors}\n"))?;
        self.put(&format!("{dir}/removable"), "0\n")?;
        fs::create_dir_all(self.base.join(&dir).join("holders"))?;
        for (file, content) in extra {
            self.put(&format!("{dir}/{file}"), content)?;
        }
        symlink(
            format!("../{device_path}"),
            self.base.join("sys/block").join(name),
        )?;
        Ok(())
    }

    pub fn partition(
        &self,
        device_path: &str,
        name: &str,
        number: u32,
        devnum: &str,
        sectors: u64,
    ) -> Result<(), Box<dyn Error>> {
        let dir = format!("sys/{device_path}/{name}");
        self.put(&format!("{dir}/dev"), &format!("{devnum}\n"))?;
        self.put(&format!("{dir}/size"), &format!("{sectors}\n"))?;
        self.put(&format!("{dir}/partition"), &format!("{number}\n"))?;
        fs::create_dir_all(self.base.join(&dir).join("holders"))?;
        Ok(())
    }

    pub fn udev(&self, devnum: &str, lines: &str) -> Result<(), Box<dyn Error>> {
        self.put(&format!("run/udev/data/b{devnum}"), lines)
    }

    pub fn mountinfo(&self, text: &str) -> Result<(), Box<dyn Error>> {
        self.put("proc/self/mountinfo", text)
    }
}

impl Drop for FakeRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}
