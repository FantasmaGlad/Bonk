// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod support;

use support::decide;

#[test]
fn present_tool_is_used_in_ci_as_elsewhere() {
    assert!(decide("gzip", true, true));
    assert!(decide("gzip", true, false));
}

#[test]
fn missing_tool_outside_ci_skips_the_test() {
    assert!(!decide("xz", false, false));
}

#[test]
#[should_panic(expected = "xz")]
fn missing_tool_in_ci_fails_the_test() {
    decide("xz", false, true);
}
