// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use super::*;

mod changed;
mod failures;
mod hybrid;
mod order;
mod stopped;
mod target;

fn write_to_key(scenario: &Scenario, source: &TempSource) -> (u8, String, String) {
    scenario.run(&[
        "write",
        "usb-a",
        &source.arg(),
        "--yes",
        "--progress",
        "none",
    ])
}
