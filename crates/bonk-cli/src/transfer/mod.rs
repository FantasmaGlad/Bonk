mod args;
mod inspect;
mod lines;
mod meter;
mod notify;
mod output;
mod repair;
mod verify;
mod write;

pub(crate) use args::*;
pub(crate) use inspect::{run_image_info, schema_image};
pub(crate) use output::{
    end_progress_line, error_event, finish, print_json, progress_mode, schema_error, schema_plan,
    schema_progress, schema_repair, schema_verify, schema_write, schema_write_extract, sink,
    target_line,
};
pub(crate) use repair::run_repair;
pub(crate) use verify::run_verify;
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
