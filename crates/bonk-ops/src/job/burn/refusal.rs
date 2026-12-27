// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::fmt;

use bonk_optical::{BurnOptions, KINDS, Kind, OpticalError, OptionRefusal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurnRefusal {
    NoCopy,
    TestCopies,
    Options(OptionRefusal),
    TestDisc(&'static Kind),
}

impl BurnRefusal {
    #[must_use]
    pub fn of(options: BurnOptions, copies: u16, disc: Option<&str>) -> Option<Self> {
        if copies == 0 {
            Some(Self::NoCopy)
        } else if options.test && copies > 1 {
            Some(Self::TestCopies)
        } else if let Some(refusal) = options.refusal() {
            Some(Self::Options(refusal))
        } else {
            disc.filter(|_| options.test)
                .and_then(untested)
                .map(Self::TestDisc)
        }
    }
}

fn untested(label: &str) -> Option<&'static Kind> {
    let mut named = KINDS.iter().filter(|kind| kind.label == label);
    let first = named.clone().next()?;
    (!named.any(Kind::tested)).then_some(first)
}

impl fmt::Display for BurnRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCopy => f.write_str("a burn makes one copy or more"),
            Self::TestCopies => f.write_str("a test burn writes nothing, so it makes no copies"),
            Self::Options(refusal) => refusal.fmt(f),
            Self::TestDisc(kind) => OpticalError::TestProfile(kind.mmc).fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bonk_optical::test_discs;

    const PLAIN: BurnOptions = BurnOptions {
        erase: false,
        test: false,
        speed: None,
    };
    const TEST: BurnOptions = BurnOptions {
        test: true,
        ..PLAIN
    };

    fn kind(label: &str) -> &'static Kind {
        KINDS
            .iter()
            .find(|kind| kind.label == label)
            .unwrap_or_else(|| panic!("{label} is a known kind"))
    }

    #[test]
    fn each_refusal_is_typed_in_the_order_the_cli_reports_it() {
        let erase_test = BurnOptions {
            erase: true,
            ..TEST
        };
        let still = BurnOptions {
            speed: Some(0),
            ..PLAIN
        };
        for (options, copies, refusal) in [
            (TEST, 0, BurnRefusal::NoCopy),
            (PLAIN, 0, BurnRefusal::NoCopy),
            (erase_test, 2, BurnRefusal::TestCopies),
            (
                erase_test,
                1,
                BurnRefusal::Options(OptionRefusal::TestErase),
            ),
            (still, 3, BurnRefusal::Options(OptionRefusal::NoSpeed)),
        ] {
            assert_eq!(BurnRefusal::of(options, copies, None), Some(refusal));
        }
        let fast = BurnOptions {
            erase: true,
            speed: Some(8),
            ..PLAIN
        };
        assert_eq!(BurnRefusal::of(fast, 5, Some("DVD+RW")), None);
        assert_eq!(BurnRefusal::of(TEST, 1, None), None);
    }

    #[test]
    fn a_test_burn_is_refused_only_on_a_disc_it_cannot_take() {
        assert_eq!(test_discs(), ["CD-R", "CD-RW", "DVD-R"]);
        for label in test_discs() {
            assert_eq!(BurnRefusal::of(TEST, 1, Some(label)), None, "{label}");
        }
        for label in ["DVD+RW", "BD-R", "CD-ROM"] {
            assert_eq!(
                BurnRefusal::of(TEST, 1, Some(label)),
                Some(BurnRefusal::TestDisc(kind(label))),
                "{label}"
            );
            assert_eq!(BurnRefusal::of(PLAIN, 1, Some(label)), None, "{label}");
        }
        assert_eq!(BurnRefusal::of(TEST, 1, Some("unknown")), None);
    }

    #[test]
    fn a_refusal_reads_as_the_cli_message() {
        for (refusal, message) in [
            (BurnRefusal::NoCopy, "a burn makes one copy or more"),
            (
                BurnRefusal::TestCopies,
                "a test burn writes nothing, so it makes no copies",
            ),
            (
                BurnRefusal::Options(OptionRefusal::TestErase),
                "a test burn writes nothing, so it erases nothing",
            ),
            (
                BurnRefusal::Options(OptionRefusal::NoSpeed),
                "a burn speed is a multiple of 1x, from 1",
            ),
            (
                BurnRefusal::TestDisc(kind("DVD+RW")),
                "a DVD+RW disc cannot be burned in test mode: a test burn takes a blank CD-R, CD-RW or DVD-R",
            ),
        ] {
            assert_eq!(refusal.to_string(), message);
        }
    }
}
