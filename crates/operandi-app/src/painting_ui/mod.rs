//! The `painting_ui` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

#[cfg(test)]
pub(crate) mod mesh_paint_tests;
pub(crate) mod mesh_paint_ui;
#[cfg(all(test, not(feature = "painting")))]
pub(crate) mod no_painting_tests;
#[cfg(feature = "painting")]
pub(crate) mod paint_tool_drop;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod paint_tool_drop_tests;
#[cfg(feature = "painting")]
pub(crate) mod painting;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_autocreate_tests;
#[cfg(feature = "painting")]
pub(crate) mod painting_brush;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_brush_tests;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_drive_tests;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_highlight_tests;
#[cfg(feature = "painting")]
pub(crate) mod painting_inks;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_inks_tests;
#[cfg(feature = "painting")]
pub(crate) mod painting_layout;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_layout_tests;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_polish_tests;
#[cfg(feature = "painting")]
pub(crate) mod painting_prefs;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_prefs_tests;
#[cfg(feature = "painting")]
pub(crate) mod painting_sculpt;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_sculpt_tests;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_speed_tests;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_starter_tests;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_subd_tests;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_tabs_tests;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_tests;
#[cfg(feature = "painting")]
pub(crate) mod painting_uv;
#[cfg(all(test, feature = "painting"))]
pub(crate) mod painting_uv_tests;
#[cfg(feature = "painting")]
pub(crate) mod painting_viewer;
