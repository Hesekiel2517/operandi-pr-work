//! The `duplication` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod duplicate_panel;
#[cfg(test)]
pub(crate) mod duplicate_tools_tests;
pub(crate) mod duplicate_transform_panel;
