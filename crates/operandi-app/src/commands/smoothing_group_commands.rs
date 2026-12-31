//! The smoothing group commands; their dialogs and palette are in
//! `polygons/smoothing_group_ui.rs`.
use super::command_handlers::{Commands, on, on_words};

pub(crate) fn register(r: &mut Commands) {
    on(r, &["smoothing group manager..."], |a, _| {
        a.toggle_smoothing_groups()
    });
    on(r, &["set smoothing group"], |a, _| {
        a.ask_set_smoothing_group()
    });
    on(r, &["select by smoothing group"], |a, _| {
        a.ask_select_smoothing_group()
    });
    on(r, &["expand selection by smoothing group"], |a, _| {
        a.execute("select.smgp mode:expand")
    });
    // Bare, the script commands open their dialogs, as poly.setPart does.
    on_words(r, &["poly.setSmooth"], |a, c| {
        if c.rest.trim().is_empty() {
            a.ask_set_smoothing_group();
        } else {
            a.headless_command(c.line);
        }
    });
    on_words(r, &["select.smgp"], |a, c| {
        if c.rest.trim().is_empty() {
            a.ask_select_smoothing_group();
        } else {
            a.headless_command(c.line);
        }
    });
}
