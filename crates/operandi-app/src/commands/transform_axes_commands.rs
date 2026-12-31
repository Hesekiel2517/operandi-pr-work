//! The World and Local buttons' command (WLT-01, WLT-02).
use super::command_handlers::{Commands, on_words};
use crate::view::action_center_menu::axes_button;
use operandi_core::command_runtime::CommandState;

const AXES: &str = "operandi.transform.axes";

pub(crate) fn register(r: &mut Commands) {
    on_words(r, &[AXES], |a, c| {
        let line = match axes_button(c.rest, a.editor.action_context) {
            // Clicking the lit one turns it off.
            Some((_, true)) => "action center none",
            Some((line, false)) => line,
            None => {
                a.status = "Use world or local".into();
                a.last_failure = Some(a.status.clone());
                return;
            }
        };
        a.execute(line);
    });
    r.answer(AXES, |a, c| {
        let button = axes_button(c.rest, a.editor.action_context);
        CommandState::lit(button.is_some_and(|(_, on)| on))
    })
    .unwrap_or_else(|e| panic!("{e}"));
}
