// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::io::Write;

use bonk_catalog::manifest::check_unsigned;

use super::CheckArgs;
use crate::errors::{Code, report};

pub(super) fn run(args: &CheckArgs, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let manifest = match std::fs::read(&args.file) {
        Ok(bytes) => bytes,
        Err(error) => {
            return report(
                err,
                Code::SourceUnreadable,
                format!("{}: {error}", args.file.display()),
            );
        }
    };
    let problems = check_unsigned(&manifest);
    if problems.is_empty() {
        return match writeln!(
            out,
            "OK: {} follows the rules of this Bonk",
            args.file.display()
        ) {
            Ok(()) => 0,
            Err(error) => report(err, Code::OutputFailed, error),
        };
    }
    for problem in &problems {
        let _ = writeln!(err, "{problem}");
    }
    report(
        err,
        Code::CatalogRefused,
        format!("{} problems in {}", problems.len(), args.file.display()),
    )
}
