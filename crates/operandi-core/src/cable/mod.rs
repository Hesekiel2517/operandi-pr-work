//! The `cable` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod cable_build;
pub(crate) mod cable_bundle;
pub(crate) mod cable_frames;
pub(crate) mod cable_grow_tree;
pub(crate) mod cable_inputs;
pub(crate) mod cable_materials;
pub(crate) mod cable_profiles;
pub(crate) mod cable_sections;
pub(crate) mod cable_sim_bake;
pub(crate) mod cable_sim_newton;
pub(crate) mod cable_sim_rod;
pub(crate) mod cable_sim_scene;
pub(crate) mod cable_strands;
pub(crate) mod cable_ties;
pub(crate) mod cable_topology;
