//! The `painting` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod mesh_paint;
#[cfg(feature = "painting")]
pub mod paint;
#[cfg(feature = "painting")]
pub mod paint_geometry_brush;
#[cfg(feature = "painting")]
pub mod paint_inks;
#[cfg(feature = "painting")]
pub mod paint_lasso;
#[cfg(feature = "painting")]
pub mod paint_sculpt;
#[cfg(feature = "painting")]
pub mod paint_starters;
#[cfg(feature = "painting")]
pub mod paint_stroke;
#[cfg(feature = "painting")]
pub mod paint_tips;
