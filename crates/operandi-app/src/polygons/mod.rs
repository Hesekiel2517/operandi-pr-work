//! The `polygons` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod bevel_panel;
pub(crate) mod cdt_dialog;
pub(crate) mod detriangulate_dialog;
#[cfg(test)]
pub(crate) mod drop_lag_tests;
pub(crate) mod edit_panel;
#[cfg(test)]
pub(crate) mod extrude_numeric_panel_live_tests;
#[cfg(test)]
pub(crate) mod extrude_spike_chain_tests;
#[cfg(test)]
pub(crate) mod flatten_ngons_ui_tests;
#[cfg(test)]
pub(crate) mod flip_basic_tests;
pub(crate) mod flip_it_dialog;
#[cfg(test)]
pub(crate) mod inset_shift_tests;
pub(crate) mod mesh_cleanup_dialog;
pub(crate) mod polygon_align;
#[cfg(test)]
pub(crate) mod polygon_align_tests;
#[cfg(test)]
pub(crate) mod polygon_collapse_tests;
pub(crate) mod polygon_part_dialog;
#[cfg(test)]
pub(crate) mod polygon_part_dialog_tests;
#[cfg(test)]
pub(crate) mod polygon_quadruple_tests;
#[cfg(test)]
pub(crate) mod polygon_reduction_tests;
#[cfg(test)]
pub(crate) mod polygon_remove_tests;
#[cfg(test)]
pub(crate) mod polygon_spin_tests;
#[cfg(test)]
pub(crate) mod polygon_split_tests;
#[cfg(test)]
pub(crate) mod polygon_triple_tests;
pub(crate) mod polygon_unify_dialog;
#[cfg(test)]
pub(crate) mod polygon_unify_tests;
pub(crate) mod reduction_panel;
pub(crate) mod relax_mesh_dialog;
#[cfg(test)]
pub(crate) mod small_commands_tab_tests;
#[cfg(test)]
pub(crate) mod smooth_shift_escape_tests;
pub(crate) mod smooth_shift_panel;
#[cfg(test)]
pub(crate) mod smooth_shift_picking_freshness_tests;
pub(crate) mod smoothing_group_ui;
pub(crate) mod spike_panel;
#[cfg(test)]
pub(crate) mod subdivide_tab_tests;
pub(crate) mod subdivide_ui;
#[cfg(test)]
pub(crate) mod subdivision_tests;
pub(crate) mod taz_kits_dialog;
#[cfg(test)]
pub(crate) mod thicken_shell_live_tests;
#[cfg(test)]
pub(crate) mod twist_bevel_tests;
