mod common;

use common::decider;

#[test]
fn present_tool_is_used_in_ci_as_elsewhere() {
    assert!(decider("gzip", true, true));
    assert!(decider("gzip", true, false));
}

#[test]
fn missing_tool_outside_ci_skips_the_test() {
    assert!(!decider("xz", false, false));
}

#[test]
#[should_panic(expected = "xz")]
fn missing_tool_in_ci_fails_the_test() {
    decider("xz", false, true);
}
