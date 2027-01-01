//! The `Reset Falloff` command (`deformers/falloff_reset_ui.rs` does it).
use super::command_handlers::{Commands, on_words};
use operandi_core::command_runtime::CommandState;

const COMMAND: &str = "Reset Falloff";

pub(crate) fn register(commands: &mut Commands) {
    on_words(commands, &[COMMAND], |a, c| a.reset_falloff_line(c.rest));
    commands
        .answer(COMMAND, |a, c| {
            CommandState::unless(a.reset_falloff_line_why(c.rest))
        })
        .unwrap_or_else(|error| panic!("{error}"));
}
