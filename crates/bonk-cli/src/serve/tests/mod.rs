// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::io::{self, Cursor, Read};
use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

use bonk_core::block::testing::SharedDevice;
use bonk_hal::awake::Awake;
use bonk_hal::{Bus, DiskKind, FilterOptions, OpenedDisk};

use super::*;
use crate::job_tests::burn::{DRIVE_ID, blank, burner};
use crate::job_tests::{TempSource, partition};
use crate::list;

mod disc;
mod disks;
mod operations;
mod protocol;

const DISK_SIZE: usize = 8 << 20;

fn usb(id: &str) -> Disk {
    Disk {
        id: id.to_owned(),
        path: format!("/dev/{id}"),
        model: "Key".to_owned(),
        serial: Some("S1".to_owned()),
        size_bytes: DISK_SIZE as u64,
        bus: Bus::Usb,
        kind: DiskKind::Physical,
        removable_flag: true,
        logical_block_size: None,
        location: None,
        fs_type: None,
        holders: vec![],
        partitions: vec![partition("/dev/x1", &[], false)],
    }
}

fn system() -> Disk {
    Disk {
        bus: Bus::Nvme,
        serial: Some("SYS".to_owned()),
        partitions: vec![partition("/dev/nvme0n1p2", &["/"], true)],
        ..usb("nvme-sys")
    }
}

struct Fake {
    device: SharedDevice,
    cfg: Config,
}

fn fake(slow: bool, enumerate: EnumerateFn) -> Fake {
    let device = SharedDevice::new(DISK_SIZE as u64, 512).unwrap();
    let device = if slow {
        device.with_write_delay(Duration::from_millis(60))
    } else {
        device
    };
    let dev = device.clone();
    let listed = Arc::clone(&enumerate);
    Fake {
        device,
        cfg: Config {
            enumerate,
            optical: Arc::new(|| burner(blank)),
            make_io: Arc::new(move |cancel| {
                let (dev, listed) = (dev.clone(), Arc::clone(&listed));
                Io {
                    prepare: Box::new(|_, _, _| Ok(())),
                    unmount: Box::new(|_, _| Ok(vec![])),
                    capabilities: Box::new(Vec::new),
                    format_partition: Box::new(|_, _, _, _| Ok(())),
                    rescan: Box::new(|_, _| Ok(())),
                    pause: Box::new(|| {}),
                    open_node: Box::new(move |path, _, _| {
                        let mut others = listed().unwrap_or_default();
                        let held = others.iter().position(|d| Path::new(&d.path) == path);
                        let disk = others.remove(held.expect("a disk at the opened path"));
                        Ok(OpenedDisk {
                            device: Box::new(dev.clone()),
                            disk,
                            others,
                        })
                    }),
                    cancelled: Box::new(move || cancel.load(Ordering::SeqCst)),
                    awake: Box::new(|_| Awake::none()),
                    awake_advice: None,
                }
            }),
            config_path: None,
            vars: vec![],
            view: ViewDefaults::default(),
            interrupted: Arc::new(|| false),
            catalog: crate::catalog::Access::default(),
        },
    }
}

fn fixed() -> EnumerateFn {
    Arc::new(|| Ok(vec![usb("usb-a"), system()]))
}

#[derive(Clone)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Write for Buffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct SlowEof {
    inner: Cursor<Vec<u8>>,
    wait: Duration,
}

impl Read for SlowEof {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n == 0 {
            std::thread::sleep(self.wait);
        }
        Ok(n)
    }
}

impl BufRead for SlowEof {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        let empty = self.inner.fill_buf()?.is_empty();
        if empty {
            std::thread::sleep(self.wait);
            return Ok(&[]);
        }
        self.inner.fill_buf()
    }
    fn consume(&mut self, amt: usize) {
        self.inner.consume(amt);
    }
}

struct UntilSeen {
    inner: Cursor<Vec<u8>>,
    output: Buffer,
    needle: String,
}

impl Read for UntilSeen {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

impl BufRead for UntilSeen {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.inner.fill_buf()?.is_empty() {
            let limit = std::time::Instant::now() + Duration::from_secs(20);
            while std::time::Instant::now() < limit {
                let text = String::from_utf8_lossy(&self.output.0.lock().unwrap()).into_owned();
                if text.contains(&self.needle) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            return Ok(&[]);
        }
        self.inner.fill_buf()
    }
    fn consume(&mut self, amt: usize) {
        self.inner.consume(amt);
    }
}

fn session_until(requests: &[&str], cfg: &Config, needle: &str) -> Vec<Value> {
    let buffer = Buffer(Arc::new(Mutex::new(Vec::new())));
    let input = UntilSeen {
        inner: Cursor::new((requests.join("\n") + "\n").into_bytes()),
        output: buffer.clone(),
        needle: needle.to_owned(),
    };
    assert_eq!(serve(input, Box::new(buffer.clone()), cfg), 0);
    let text = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    text.lines()
        .map(|l| serde_json::from_str(l).expect("each line is JSON"))
        .collect()
}

fn session(requests: &[&str], cfg: &Config, wait: Duration) -> Vec<Value> {
    let buffer = Buffer(Arc::new(Mutex::new(Vec::new())));
    let input = SlowEof {
        inner: Cursor::new((requests.join("\n") + "\n").into_bytes()),
        wait,
    };
    let code = serve(input, Box::new(buffer.clone()), cfg);
    assert_eq!(code, 0);
    let text = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    text.lines()
        .map(|l| serde_json::from_str(l).expect("each line is JSON"))
        .collect()
}

fn quick_session(requests: &[&str]) -> Vec<Value> {
    session(requests, &fake(false, fixed()).cfg, Duration::ZERO)
}

fn response(messages: &[Value], id: u64) -> &Value {
    messages
        .iter()
        .find(|m| m["id"] == id)
        .expect("response expected")
}
