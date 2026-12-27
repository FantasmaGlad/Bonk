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
    fields.0.replace('\0', " ")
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
