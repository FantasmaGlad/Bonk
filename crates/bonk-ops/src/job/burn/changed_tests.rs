// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#![allow(clippy::unwrap_used)]

use std::cell::Cell;

use bonk_core::write::Phase;
use bonk_hal::{Disk, EnumerateError};
use bonk_optical::BLOCK;
use bonk_optical::sim::Sim;

use super::bench::{Bench, CD_R, CD_R_BLOCKS, image};
use super::*;

fn vhd(image: &[u8]) -> Vec<u8> {
    let mut footer = vec![0u8; 512];
    footer[..8].copy_from_slice(b"conectix");
    footer[16..24].fill(0xFF);
    footer[48..56].copy_from_slice(&(image.len() as u64).to_be_bytes());
    footer[60..64].copy_from_slice(&2u32.to_be_bytes());
    let sum: u32 = footer.iter().map(|byte| u32::from(*byte)).sum();
    footer[64..68].copy_from_slice(&(!sum).to_be_bytes());
    [image, &footer].concat()
}

pub(super) fn sha256(bytes: &[u8]) -> String {
    let mut bytes = bytes;
    engine::hash_stream(&mut bytes, None, DEFAULT_CHUNK, &mut |_| Control::Continue).unwrap()
}

type Stop = fn(Phase, bool) -> bool;

fn burned(
    bench: &Bench,
    job: &BurnJob,
    rewrite: Option<(usize, &[u8])>,
    stop: Stop,
) -> Result<BurnDone, JobError> {
    let enumerate = || -> Result<Vec<Disk>, EnumerateError> { Ok(Vec::new()) };
    let deps = Deps {
        enumerate: &enumerate,
        io: &bench.io(),
    };
    let (reads, written) = (Cell::new(0), Cell::new(false));
    burn(job, &bench.optical(), &deps, &mut |p| {
        if p.phase == Phase::Source {
            reads.set(reads.get() + 1);
            if let Some((_, bytes)) = rewrite.filter(|(at, _)| *at == reads.get()) {
                std::fs::write(&bench.image, bytes).unwrap();
            }
        }
        written.set(written.get() || p.phase == Phase::Close);
        if stop(p.phase, written.get()) {
            Control::Cancel
        } else {
            Control::Continue
        }
    })
}

#[test]
fn an_image_rewritten_after_its_hash_check_is_not_said_to_match_once_burned() {
    const CHECKED: usize = 1;
    const MEASURED: usize = 2;
    let (before, after) = (image(3 * BLOCK), vec![9; 3 * BLOCK]);
    let images = [
        ("raw", before.clone(), after.clone()),
        ("vhd", vhd(&before), vhd(&after)),
    ];
    for (name, before, after) in images {
        for (read, verify, test) in [
            (CHECKED, true, false),
            (CHECKED, false, false),
            (MEASURED, true, false),
            (MEASURED, false, false),
            (MEASURED, true, true),
        ] {
            let said = format!("{name}, read {read}, verify {verify}, test {test}");
            let blank = || Sim::blank(CD_R, CD_R_BLOCKS);
            let bench = Bench::new(blank(), "changed", &before);
            let job = BurnJob {
                expected_sha256: Some(sha256(&before)),
                verify,
                test,
                ..bench.job()
            };
            let done = burned(&bench, &job, None, |_, _| false).unwrap();
            assert!(done.sha256_checked && done.burned.is_some(), "{said}");

            let bench = Bench::new(blank(), "changed", &before);
            let error = burned(&bench, &job, Some((read, &after)), |_, _| false)
                .err()
                .unwrap_or_else(|| panic!("said to match: {said}"));
            assert_eq!(
                error.code,
                Code::VerifyMismatch,
                "{said}: {}",
                error.message
            );
        }
    }
}

#[test]
fn a_cancel_while_the_burned_image_is_read_again_is_a_cancel() {
    let source = vhd(&image(BLOCK));
    let bench = Bench::new(Sim::blank(CD_R, CD_R_BLOCKS), "changed-cancel", &source);
    let job = BurnJob {
        expected_sha256: Some(sha256(&source)),
        ..bench.job()
    };
    let stop: Stop = |phase, closed| closed && phase == Phase::Source;
    let error = burned(&bench, &job, None, stop).err().unwrap();
    assert_eq!(error.code, Code::Cancelled, "{}", error.message);
}
