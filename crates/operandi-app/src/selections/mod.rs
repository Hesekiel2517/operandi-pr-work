//! The `selections` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod convert_ui;
#[cfg(test)]
pub(crate) mod convert_ui_tests;
pub(crate) mod lasso;
#[cfg(test)]
pub(crate) mod lasso_ui_tests;
#[cfg(test)]
pub(crate) mod loop_extend_tests;
#[cfg(test)]
pub(crate) mod multi_active_tests;
pub(crate) mod select_panel;
#[cfg(test)]
pub(crate) mod select_tab_tests;
pub(crate) mod select_tools_ui;
pub(crate) mod selection_set_dialog;
#[cfg(test)]
pub(crate) mod selection_ui_tests;
#[cfg(test)]
pub(crate) mod taz_kits_ui_tests;
