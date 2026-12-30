// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::path::Path;

pub(crate) use bonk_ui::catalog::*;

use super::command::run_json_through;
use crate::exits::Exit;

pub(crate) fn read(
    program: &Path,
    tor: Option<&str>,
    outside_tor: Option<&Exit>,
) -> Result<Shelf, String> {
    let mut args = ["catalog", "list", "--json"].map(str::to_owned).to_vec();
    args.extend(bonk_ui::command::tor_args(tor));
    let output = run_json_through(program, &args, outside_tor)?;
    serde_json::from_slice(&output)
        .map(|report| bonk_ui::catalog::shelf(&report))
        .map_err(|e| e.to_string())
}
