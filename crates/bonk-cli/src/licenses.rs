use std::io::{self, Write};

use crate::errors::{Code, report};

const OWN: &str = include_str!("../../../LICENSE");
const THIRD_PARTY: &str = include_str!(concat!(env!("OUT_DIR"), "/notices.txt"));
const ABSENT: &str = concat!(
    "This build does not hold the licenses of the third-party software: the releases of ",
    env!("CARGO_PKG_REPOSITORY"),
    " do."
);

fn print(third_party: &str, out: &mut dyn Write) -> io::Result<()> {
    let others = if third_party.is_empty() {
        ABSENT
    } else {
        third_party.trim_end()
    };
    writeln!(out, "Bonk\n\n{}\n\n{others}", OWN.trim_end())
}

pub(crate) fn run_licenses<O: Write, E: Write>(out: &mut O, err: &mut E) -> u8 {
    match print(THIRD_PARTY, out) {
        Ok(()) => 0,
        Err(error) => report(err, Code::OutputFailed, error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printed(third_party: &str) -> String {
        let mut out = Vec::new();
        print(third_party, &mut out).map_or_else(
            |error| error.to_string(),
            |()| String::from_utf8_lossy(&out).into_owned(),
        )
    }

    #[test]
    fn own_license_comes_before_those_of_others() {
        let text = printed("serde 1.0.0\n\nMIT\n\n");
        assert!(text.starts_with("Bonk\n\nMIT License\n"), "{text}");
        assert!(
            text.ends_with("SOFTWARE.\n\nserde 1.0.0\n\nMIT\n"),
            "{text}"
        );
    }

    #[test]
    fn build_without_the_licenses_says_where_they_are() {
        let place = format!("the releases of {} do.\n", env!("CARGO_PKG_REPOSITORY"));
        assert!(printed("").ends_with(&place));
    }
}
