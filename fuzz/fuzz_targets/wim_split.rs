#![no_main]
use bonk_core::wim;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some(header) = data.get(..208) else {
        return;
    };
    let size = data.len() as u64;
    let Ok(found) = wim::read_header(header, size) else {
        return;
    };
    let (Ok(start), Ok(len)) = (
        usize::try_from(found.lookup_offset),
        usize::try_from(found.lookup_len),
    ) else {
        return;
    };
    let Some(lookup) = data.get(start..start.saturating_add(len)) else {
        return;
    };
    // Far under the real limit, so that inputs of a few kilobytes are split into several parts too.
    let _ = wim::split(header, lookup, size, 1 + size / 2);
});
