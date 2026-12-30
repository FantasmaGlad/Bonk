// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use bonk_core::{BlockDevice, MemoryDevice};

use super::*;

const SIZE: usize = 9 << 20;

fn moved_by_this_thread(counter: &str) -> Option<u64> {
    fs::read_to_string("/proc/thread-self/io")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(counter)?.trim().parse().ok())
}

#[test]
fn a_saved_image_is_read_back_from_its_disk_and_not_from_memory() {
    let program = std::env::current_exe().unwrap();
    let name = format!("bonk-read-back-{}", std::process::id());
    let destination = program.with_file_name(name);
    let mut device = MemoryDevice::new(SIZE as u64, 512).unwrap();
    let mut state = 1u32;
    let noise: Vec<u8> = std::iter::repeat_with(|| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 24) as u8
    })
    .take(SIZE)
    .collect();
    device.write_at(0, &noise).unwrap();

    let written_before = moved_by_this_thread("write_bytes:");
    let file = create(&destination).unwrap();
    let saved = copy(&mut device, file, &mut |_| Control::Continue).unwrap();
    let written = moved_by_this_thread("write_bytes:");
    let read_before = moved_by_this_thread("read_bytes:");
    let verified = read_back(&destination, &saved, &mut |_| Control::Continue);
    let read = moved_by_this_thread("read_bytes:");
    fs::remove_file(&destination).unwrap();

    verified.unwrap();
    let reaches_a_disk = written > written_before;
    if reaches_a_disk {
        let fetched = read.unwrap() - read_before.unwrap();
        assert!(
            fetched > SIZE as u64 / 2,
            "{fetched} of {SIZE} bytes read back"
        );
    }
}
