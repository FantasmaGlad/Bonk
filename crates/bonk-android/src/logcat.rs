// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt::Write as _;

use log::kv::{Error, Key, Value, VisitSource};
use log::{Level, LevelFilter, Log, Metadata, Record};

struct Logcat;

pub(crate) fn install() {
    if log::set_logger(&Logcat).is_ok() {
        log::set_max_level(LevelFilter::Warn);
    }
}

impl Log for Logcat {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= LevelFilter::Warn && metadata.target().starts_with("bonk")
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            write(record.level(), &line_of(record));
        }
    }

    fn flush(&self) {}
}

struct Fields(String);

impl<'kvs> VisitSource<'kvs> for Fields {
    fn visit_pair(&mut self, key: Key<'kvs>, value: Value<'kvs>) -> Result<(), Error> {
        write!(self.0, " {key}={value}").map_err(Error::from)
    }
}

fn line_of(record: &Record<'_>) -> String {
    let mut fields = Fields(format!("{}: {}", record.target(), record.args()));
    let _ = record.key_values().visit(&mut fields);
    with_bare_addresses(&fields.0.replace('\0', " "))
}

fn with_bare_addresses(line: &str) -> String {
    let mut shown = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("://") {
        let (before, address) = rest.split_at(start + 3);
        shown.push_str(before);
        let end = address
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\''))
            .unwrap_or(address.len());
        let (address, after) = address.split_at(end);
        let place = address.split(['?', '#']).next().unwrap_or_default();
        let host_end = place.find('/').unwrap_or(place.len());
        let (host, path) = place.split_at(host_end);
        shown.push_str(host.rsplit('@').next().unwrap_or_default());
        shown.push_str(path);
        if place.len() < address.len() {
            shown.push_str("?***");
        }
        rest = after;
    }
    shown.push_str(rest);
    shown
}

#[cfg(target_os = "android")]
fn write(level: Level, line: &str) {
    use std::ffi::{CStr, CString, c_char, c_int};

    const TAG: &CStr = c"Bonk";
    const WARN: c_int = 5;
    const ERROR: c_int = 6;

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    let priority = if level == Level::Error { ERROR } else { WARN };
    if let Ok(text) = CString::new(line) {
        // SAFETY: both pointers are strings that end with NUL and live until the call returns.
        unsafe { __android_log_write(priority, TAG.as_ptr(), text.as_ptr()) };
    }
}

#[cfg(not(target_os = "android"))]
fn write(level: Level, line: &str) {
    eprintln!("{level} {line}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled(level: Level, target: &str) -> bool {
        Logcat.enabled(&Metadata::builder().level(level).target(target).build())
    }

    #[test]
    fn warnings_of_bonk_alone_are_kept() {
        assert!(enabled(Level::Error, "bonk::write"));
        assert!(enabled(Level::Warn, "bonk::vault"));
        assert!(!enabled(Level::Info, "bonk::write"));
        assert!(!enabled(Level::Error, "rustls::client"));
    }

    #[test]
    fn address_is_written_without_what_it_may_hide() {
        for (line, expected) in [
            (
                "https://me:secret@host.org/a/x.iso?token=1&b: response lost",
                "https://host.org/a/x.iso?*** response lost",
            ),
            (
                "from \"http://me@host:81/x#part\" to https://h.org/@y/z",
                "from \"http://host:81/x?***\" to https://h.org/@y/z",
            ),
            ("https://host?key=1", "https://host?***"),
            (
                "'https://a:b@h/x' then https://c:d@i/y?z=1",
                "'https://h/x' then https://i/y?***",
            ),
            (
                "socks5h://a:b@c@127.0.0.1:9050 refused",
                "socks5h://127.0.0.1:9050 refused",
            ),
            ("no address: 10 % of é", "no address: 10 % of é"),
            ("://", "://"),
        ] {
            assert_eq!(with_bare_addresses(line), expected);
        }
        let record = Record::builder()
            .target("bonk::catalog")
            .args(format_args!("download interrupted: https://a:b@h/x"))
            .build();
        assert_eq!(
            line_of(&record),
            "bonk::catalog: download interrupted: https://h/x"
        );
    }

    #[test]
    fn line_holds_the_target_the_message_and_the_fields() {
        let fields = [
            ("refusal", "sense 05/24/00"),
            ("write_cache", "Unre\0ported"),
        ];
        let record = Record::builder()
            .level(Level::Warn)
            .target("bonk::write")
            .args(format_args!("drive refuses to flush its cache"))
            .key_values(&fields)
            .build();
        assert_eq!(
            line_of(&record),
            "bonk::write: drive refuses to flush its cache refusal=sense 05/24/00 write_cache=Unre ported"
        );
    }
}
