// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

mod args;
mod backup;
mod burn;
mod inspect;
mod lines;
mod meter;
mod output;
mod repair;
mod verify;
mod write;

pub(crate) use args::*;
pub(crate) use backup::{
    backs_up_a_disc, run_backup, run_backup_disc, schema_backup, schema_backup_disc,
};
pub(crate) use burn::{BurnArgs, run_burn, schema_burn};
pub(crate) use inspect::{run_image_info, schema_image};
pub(crate) use output::{
    end_progress_line, finish, print_outcome, progress_mode, schema_error, schema_plan,
    schema_progress, schema_repair, schema_verify, schema_write, schema_write_extract, sink,
    target_line,
};
pub(crate) use repair::run_repair;
pub(crate) use verify::{
    DiscSource, disc_reference, run_verify, run_verify_disc, schema_verify_disc, verifies_a_disc,
};
pub(crate) use write::run_write;

#[cfg(test)]
mod tests {
    use super::output::progress_mode;
    use super::*;

    #[test]
    fn quiet_removes_only_automatic_progress() {
        assert!(matches!(
            progress_mode(ProgressMode::Auto, true),
            ProgressMode::None
        ));
        assert!(matches!(
            progress_mode(ProgressMode::Auto, false),
            ProgressMode::Auto
        ));
        assert!(matches!(
            progress_mode(ProgressMode::Json, true),
            ProgressMode::Json
        ));
    }
}
