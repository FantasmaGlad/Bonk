// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::{self, Cursor, Read};

use super::Bzip2Reader;

const EMPTY: &[u8] = include_bytes!("fixtures/empty.bz2");
const RUNS: &[u8] = include_bytes!("fixtures/runs.bz2");
const SAMPLE: &[u8] = include_bytes!("fixtures/sample.bz2");
const BLOCKS: &[u8] = include_bytes!("fixtures/blocks.bz2");

fn sample(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 % 251) as u8).collect()
}

fn runs() -> Vec<u8> {
    [&[b'a'; 1000][..], &[b'b'; 5], &[b'c'; 4], &[b'd'; 3]].concat()
}

fn blocks(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut state: u64 = 1;
    while out.len() < len {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        if (state >> 40).is_multiple_of(97) {
            let count = ((state >> 20) % 400) as usize;
            out.resize(out.len() + count, (state >> 32) as u8);
        } else {
            out.push(b"acgt"[(state >> 62) as usize]);
        }
    }
    out.truncate(len);
    out
}

fn decode(packed: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    Bzip2Reader::new(Cursor::new(packed))?.read_to_end(&mut out)?;
    Ok(out)
}

fn error_of(packed: &[u8]) -> String {
    decode(packed)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default()
}

#[test]
fn outputs_equal_those_of_bzip2() -> io::Result<()> {
    assert_eq!(decode(EMPTY)?, b"");
    assert_eq!(decode(RUNS)?, runs());
    assert_eq!(decode(SAMPLE)?, sample(50_000));
    assert_eq!(decode(BLOCKS)?, blocks(250_000));
    Ok(())
}

#[test]
fn concatenated_streams_are_read_in_turn() -> io::Result<()> {
    let packed = [SAMPLE, EMPTY, RUNS, BLOCKS].concat();
    let expected = [sample(50_000), runs(), blocks(250_000)].concat();
    assert_eq!(decode(&packed)?, expected);
    Ok(())
}

#[test]
fn small_reads_give_the_same_bytes() -> io::Result<()> {
    let mut reader = Bzip2Reader::new(Cursor::new(RUNS))?;
    let mut out = Vec::new();
    let mut byte = [0u8; 1];
    while reader.read(&mut byte)? == 1 {
        out.push(byte[0]);
    }
    assert_eq!(out, runs());
    Ok(())
}

#[test]
fn a_randomised_block_is_refused_by_name() {
    let mut packed = SAMPLE.to_vec();
    packed[14] |= 0x80;
    assert!(error_of(&packed).contains("randomised block"));
}

#[test]
fn damaged_streams_are_read_errors() {
    let mut corrupt = BLOCKS.to_vec();
    let middle = corrupt.len() / 2;
    corrupt[middle] ^= 0x10;
    let cases = [
        (corrupt, "bzip2: "),
        (BLOCKS[..BLOCKS.len() - 3].to_vec(), "ends inside a block"),
        ([SAMPLE, b"trailing data"].concat(), "not a bzip2 stream"),
        ([b"BZh0", &SAMPLE[4..]].concat(), "block size out of range"),
        (
            [&SAMPLE[..4], &[0u8; 6], &SAMPLE[10..]].concat(),
            "block signature missing",
        ),
    ];
    for (packed, expected) in cases {
        let error = error_of(&packed);
        assert!(error.contains(expected), "{expected}: {error}");
    }
}

#[test]
fn the_stream_crc_is_checked() {
    let mut packed = SAMPLE.to_vec();
    let last = packed.len() - 2;
    packed[last] ^= 0x01;
    assert!(error_of(&packed).contains("CRC"));
}
