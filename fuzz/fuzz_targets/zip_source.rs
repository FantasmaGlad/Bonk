#![no_main]

use std::io::{self, Read};
use std::sync::Arc;

use bonk_core::codec::zip::source;
use bonk_core::read_at::ReadAt;
use libfuzzer_sys::fuzz_target;

/// Output cap: a decompression bomb is legitimate input, it must not exhaust the fuzzer's memory or time.
const MAX_OUTPUT: u64 = 16 * 1024 * 1024;

struct Bytes(Vec<u8>);

impl ReadAt for Bytes {
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.0.read_exact_at(offset, buf)
    }
}

fuzz_target!(|data: &[u8]| {
    let len = data.len() as u64;
    if let Ok(source) = source(Arc::new(Bytes(data.to_vec())), len, None) {
        let _ = io::copy(&mut source.reader.take(MAX_OUTPUT), &mut io::sink());
    }
});
