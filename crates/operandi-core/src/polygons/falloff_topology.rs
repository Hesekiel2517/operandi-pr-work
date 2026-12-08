//! What a falloff does to the topology of the polygon tools that build new
//! geometry (spec falloff-more-tools-2026-12-02, FAL-T-04, FAL-B2-01):
//! Extrude, Inset and Shift leave out every selected polygon with a
//! zero-weight corner, and those polygons stay as they are, still selected.
use crate::Mesh;
use crate::extrude::{ExtrudeMode, auto_extrude_is_thick};

/// Below this a falloff weight counts as zero. The measured cases show
/// weight 0.01 still extrudes (FAL-B2-01), so only a true zero counts.
pub const ZERO_WEIGHT: f64 = 1e-12;

/// Whether point `v`'s falloff weight counts as zero.
pub fn is_zero_weight(weights: &[f64], v: u32) -> bool {
    weights
        .get(v as usize)
        .is_some_and(|w| w.abs() < ZERO_WEIGHT)
}

/// `selected` split into the polygons a tool works on and those it leaves
/// out because a corner has zero weight (FOM-04..06), in selection order.
pub fn split_zero_weight_polygons(
    mesh: &Mesh,
    selected: &[u32],
    weights: &[f64],
) -> (Vec<u32>, Vec<u32>) {
    selected.iter().partition(|&&f| {
        !mesh.faces[f as usize]
            .vertices
            .iter()
            .any(|&v| is_zero_weight(weights, v))
    })
}

/// The mean falloff weight of polygon `f`'s corners: Shift moves each
/// polygon by it (FOM-05).
pub fn mean_corner_weight(mesh: &Mesh, f: usize, weights: &[f64]) -> f64 {
    let ring = &mesh.faces[f].vertices;
    ring.iter().map(|&v| weights[v as usize]).sum::<f64>() / ring.len().max(1) as f64
}

/// How Extrude splits a selection under a falloff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FalloffExtrudePlan {
    /// The polygons that are extruded.
    pub extruded: Vec<u32>,
    /// Selected polygons left as they are: they stay selected.
    pub left_out: Vec<u32>,
    /// Auto is settled on the whole selection, so leaving a polygon out
    /// doesn't turn a Thick extrude into a Shift one (FAL-O-08 keeps the
    /// back cap).
    pub mode: ExtrudeMode,
}

/// Extrude under a falloff: weights 1, 0.5, 0.1 and 0.01 keep the full
/// topology, and a polygon with any zero-weight corner isn't extruded
/// (FAL-B2-01, FOM-06).
pub fn falloff_extrude_plan(
    mesh: &Mesh,
    selected: &[u32],
    mode: ExtrudeMode,
    weights: &[f64],
) -> FalloffExtrudePlan {
    let (extruded, left_out) = split_zero_weight_polygons(mesh, selected, weights);
    let mode = match mode {
        ExtrudeMode::Auto if auto_extrude_is_thick(mesh, selected) => ExtrudeMode::Thick,
        ExtrudeMode::Auto => ExtrudeMode::Shift,
        m => m,
    };
    FalloffExtrudePlan {
        extruded,
        left_out,
        mode,
    }
}
