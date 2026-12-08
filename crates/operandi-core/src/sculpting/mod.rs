//! The `sculpting` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod brush_engine;
pub mod multires;
pub mod remesh;
pub mod remesh_voxel;
pub mod sculpt;
/// Blender-derived brush maths (GPL-2.0-or-later, see the module header).
pub mod sculpt_blender;
