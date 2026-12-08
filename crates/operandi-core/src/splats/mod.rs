//! The `splats` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod splat_cloud;
pub mod splat_deform;
pub mod splat_filter;
pub mod splat_sort;
