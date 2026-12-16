//! The clone effector's shared rows on the clone ops (Array, Clone,
//! Mirror, Radial Array, Scatter Clone): MPA-12 keeps each clone op as one
//! op, so the effector's rows sit on the op itself. Saved names and
//! defaults from the clone-family settings list (research efb9744,
//! 2026-12-16); meanings from the properties audit (MPA GAP-TABLE).
//!
//! - **Vertex Only** clones the points only, no polygons.
//! - **Scale Pivot** is the point of the source's bounding box the copies
//!   are scaled about (new ops: Bottom). Files saved before it existed
//!   read Center, which is how they were built. Front/Back = +Z/−Z
//!   *provisional* (MFP-Q9).
//! - **Source**, **Source Index** and the curve-source rows (Curve
//!   Subdivision Tolerance, Offset X/Y, Reverse X/Y) are kept and saved
//!   under the reference's names, but not shown: Operandi copies only the
//!   op's own mesh (DS-15, UIC-117), and the curve rows only matter for a
//!   curve source. *Provisional* (MFP-Q9).
use crate::meshop_types::{Field, FieldKind};
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};

/// Scale Pivot's choices, in the reference's order (saved as the index).
pub(crate) const SCALE_PIVOTS: [&str; 7] =
    ["Center", "Top", "Bottom", "Left", "Right", "Front", "Back"];
const PIVOT_CENTER: u32 = 0;
/// The reference's default for a new op.
const PIVOT_BOTTOM: u32 = 2;
/// "..." = every source in turn (the only source Operandi has).
const EVERY_SOURCE: &str = "...";
/// The reference's Curve Subdivision Tolerance default, metres.
const CURVE_TOLERANCE: f64 = 0.001;

/// The effector rows every clone op saves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectorRows {
    #[serde(rename = "vertexOnly", default)]
    pub vertex_only: bool,
    /// Index into [`SCALE_PIVOTS`].
    #[serde(rename = "scalePivot", default = "pivot_before_it_existed")]
    pub scale_pivot: u32,
    /// 0 = the active mesh (the reference's other sources aren't built).
    #[serde(default)]
    pub source: u32,
    #[serde(rename = "sourceIndex", default = "every_source")]
    pub source_index: String,
    #[serde(default = "curve_tolerance")]
    pub tolerance: f64,
    #[serde(default)]
    pub offsetx: f64,
    #[serde(default)]
    pub offsety: f64,
    #[serde(default)]
    pub reversex: bool,
    #[serde(default)]
    pub reversey: bool,
}
impl Default for EffectorRows {
    fn default() -> Self {
        Self {
            vertex_only: false,
            scale_pivot: PIVOT_BOTTOM,
            source: 0,
            source_index: every_source(),
            tolerance: CURVE_TOLERANCE,
            offsetx: 0.,
            offsety: 0.,
            reversex: false,
            reversey: false,
        }
    }
}
fn pivot_before_it_existed() -> u32 {
    PIVOT_CENTER
}
fn every_source() -> String {
    EVERY_SOURCE.into()
}
fn curve_tolerance() -> f64 {
    CURVE_TOLERANCE
}

impl EffectorRows {
    /// Refuses values no row can hold.
    pub fn check(&self) -> Result<()> {
        if self.scale_pivot as usize >= SCALE_PIVOTS.len() {
            return Err("Scale Pivot must be 0 to 6 (Center ... Back)".into());
        }
        crate::mesh_stack_builtin::finite(
            &[self.tolerance, self.offsetx, self.offsety],
            "Curve Subdivision Tolerance and Offset",
        )
    }
    /// The point of `faces`' bounding box the copies scale about.
    pub fn pivot(&self, mesh: &Mesh, faces: &[usize]) -> DVec3 {
        let Some((lo, hi)) = bounds(mesh, faces) else {
            return DVec3::ZERO;
        };
        let mut p = (lo + hi) / 2.;
        match self.scale_pivot {
            1 => p.y = hi.y,
            2 => p.y = lo.y,
            3 => p.x = lo.x,
            4 => p.x = hi.x,
            5 => p.z = hi.z,
            6 => p.z = lo.z,
            _ => {}
        }
        p
    }
    /// `mesh` (a copy op's result whose last `new_faces` polygons are
    /// the copies) with Vertex Only applied: the copies' polygons go and
    /// their points stay. Unchanged when Vertex Only is off.
    pub fn points_only(&self, mesh: Mesh, new_faces: usize) -> Result<Mesh> {
        if !self.vertex_only || new_faces == 0 {
            return Ok(mesh);
        }
        let keep = mesh.faces.len().saturating_sub(new_faces);
        let kept = crate::clipboard::whole_faces(&mesh, |f| f < keep);
        let every: std::collections::BTreeSet<u32> = (0..mesh.vertices.len() as u32).collect();
        Ok(crate::clipboard::subset(&mesh, &kept, &every)?.0)
    }
}

/// `m` scaling about `pivot`: `m` with `pivot` held still.
pub(crate) fn about(pivot: DVec3, m: DMat4) -> DMat4 {
    DMat4::from_translation(pivot) * m * DMat4::from_translation(-pivot)
}

fn bounds(mesh: &Mesh, faces: &[usize]) -> Option<(DVec3, DVec3)> {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for &f in faces {
        for &v in &mesh.faces.get(f)?.vertices {
            let p = mesh.vertices[v as usize];
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
}

/// The rows' fields: Vertex Only and Scale Pivot shown, the rest saved
/// only (see the module notes).
pub(crate) fn fields() -> Vec<Field> {
    let hidden = |key: &'static str| Field::new(key, key, FieldKind::Hidden);
    vec![
        Field::new("vertexOnly", "Vertex Only", FieldKind::Check),
        Field::new(
            "scalePivot",
            "Scale Pivot",
            FieldKind::Choice(SCALE_PIVOTS.iter().map(|n| (*n).into()).collect()),
        ),
        hidden("source"),
        hidden("sourceIndex"),
        hidden("tolerance"),
        hidden("offsetx"),
        hidden("offsety"),
        hidden("reversex"),
        hidden("reversey"),
    ]
}

/// Why Scale Pivot does nothing on an op whose copies are never scaled
/// (Mirror, Radial Array), UIC-117.
pub(crate) fn unscaled_pivot(key: &str) -> Option<String> {
    (key == "scalePivot").then(|| "This operation doesn't scale its copies".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_cube() -> Mesh {
        crate::cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap()
    }

    #[test]
    fn old_files_read_center_and_new_ops_start_at_bottom() {
        let old: EffectorRows = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(old.scale_pivot, PIVOT_CENTER);
        assert_eq!(EffectorRows::default().scale_pivot, PIVOT_BOTTOM);
        assert_eq!(old.source_index, "...");
        assert_eq!(old.tolerance, 0.001);
    }

    #[test]
    fn pivots_sit_on_the_bounding_box() {
        let m = unit_cube();
        let faces: Vec<usize> = (0..m.faces.len()).collect();
        let at = |i| {
            EffectorRows {
                scale_pivot: i,
                ..Default::default()
            }
            .pivot(&m, &faces)
        };
        assert_eq!(at(0), DVec3::ZERO);
        assert_eq!(at(1), DVec3::new(0., 0.5, 0.));
        assert_eq!(at(2), DVec3::new(0., -0.5, 0.));
        assert_eq!(at(3), DVec3::new(-0.5, 0., 0.));
        assert_eq!(at(4), DVec3::new(0.5, 0., 0.));
        assert_eq!(at(5), DVec3::new(0., 0., 0.5));
        assert_eq!(at(6), DVec3::new(0., 0., -0.5));
    }
}
