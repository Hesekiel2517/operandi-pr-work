//! The `anim` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod anim_keys;
pub(crate) mod anim_switch;
pub(crate) mod anim_ui;
#[cfg(test)]
pub(crate) mod anim_ui_tests;
#[cfg(test)]
pub(crate) mod animated_scene_frames_tests;
pub(crate) mod channel_links_ui;
#[cfg(test)]
pub(crate) mod channel_panel_tests;
pub(crate) mod channel_panel_ui;
pub(crate) mod channel_row;
pub(crate) mod clip_picker;
pub(crate) mod physics_cache_bar;
pub(crate) mod playback_clock;
pub(crate) mod playblast_alpha;
pub(crate) mod playblast_output;
#[cfg(test)]
pub(crate) mod time_settings_tests;
pub(crate) mod timeline;
#[cfg(test)]
pub(crate) mod timeline_drag_tests;
