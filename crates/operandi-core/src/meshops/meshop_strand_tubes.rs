//! Strand Tubes as a Mesh Stack op (`strand.tubes`, Operandi's own id):
//! a thin tube round each polyline, so strands (Grow Strands, simulated
//! hair, cables, grass) show with their thickness in the viewport, which
//! draws polylines one pixel wide (renders draw strands with widths as
//! hair curves themselves, strand_export.rs in operandi-cycles).
//!
//! Each tube has Sides sides. Its thickness at each point is the point's
//! value in the "widths" weight map (Grow Strands writes it, root to tip)
//! times Width Scale; points without one use Width. The ring round each
//! point is carried along the strand without turning about it (parallel
//! transport), so a curl doesn't twist the tube flat. The tube's polygons
//! take the polyline's material and part, are smooth, and get UVs in UV
//! Map: U round the tube, V from 0 at the strand's first point to 1 at its
//! last, so a gradient can colour hair from root to tip. With Keep Strands
//! off the polylines (and points only they use) go.
//!
//! Simulated strands use the same tubes (`tubes` below) after their
//! simulation (physics_cloth.rs, Show As Tubes).
//!
//! Our own design. Names and defaults are provisional (PHYS-Q15).
use crate::mesh_stack_builtin::{check, count, distance};
use crate::meshop_curve_common::drop_faces;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_strand_grow::WIDTHS_MAP;
use crate::{Mesh, Result};
use glam::{DQuat, DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

pub const ID: &str = "strand.tubes";
/// The UV map the tubes' UVs go in by default.
pub const UV_MAP: &str = "Strand UV";
/// The fewest and most sides a tube has.
const FEWEST_SIDES: u32 = 3;
const MOST_SIDES: u32 = 32;
/// Shorter than this a span has no direction.
const TINY: f64 = 1.0e-12;

/// How the tubes look.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StrandTubesOp {
    pub sides: u32,
    /// Thickness where a point has no width, metres.
    pub width: f64,
    /// Scales every thickness.
    pub width_scale: f64,
    /// The UV map the tubes' UVs go in (empty: none).
    pub uv_map: String,
    /// Keep the polylines as well as the tubes.
    pub keep_strands: bool,
}

impl Default for StrandTubesOp {
    /// Provisional: thin four-sided tubes, a millimetre thick.
    fn default() -> Self {
        Self {
            sides: 4,
            width: 0.001,
            width_scale: 1.0,
            uv_map: UV_MAP.into(),
            keep_strands: false,
        }
    }
}

impl TypedOp for StrandTubesOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        if !(self.width.is_finite() && self.width_scale.is_finite()) {
            return Err("Width and Width Scale must be numbers".into());
        }
        Ok(tubes(ctx.input, self))
    }
}

/// `mesh` with a tube round each of its polylines (and, unless `look`
/// keeps them, without the polylines).
pub fn tubes(mesh: &Mesh, look: &StrandTubesOp) -> Mesh {
    let lines: BTreeSet<usize> = (0..mesh.faces.len())
        .filter(|&f| mesh.is_polyline(f) && mesh.faces[f].vertices.len() >= 2)
        .collect();
    if lines.is_empty() {
        return mesh.clone();
    }
    let mut out = if look.keep_strands {
        mesh.clone()
    } else {
        drop_faces(mesh, &lines).unwrap_or_else(|_| mesh.clone())
    };
    let uv_map = look.uv_map.trim();
    if !uv_map.is_empty() && !out.uv_maps.contains_key(uv_map) {
        let rows = out.faces.iter().map(|f| vec![None; f.vertices.len()]);
        out.uv_maps.insert(uv_map.into(), rows.collect());
    }
    let widths = mesh.attributes.typed_maps.get(WIDTHS_MAP);
    let sides = look.sides.clamp(FEWEST_SIDES, MOST_SIDES);
    for &f in &lines {
        let ids = &mesh.faces[f].vertices;
        let points: Vec<DVec3> = ids.iter().map(|&v| mesh.vertices[v as usize]).collect();
        let radii: Vec<f64> = ids
            .iter()
            .map(|v| {
                let w = widths.and_then(|m| m.points.get(v)).and_then(|w| w.first());
                0.5 * w.copied().unwrap_or(look.width).max(0.0) * look.width_scale.max(0.0)
            })
            .collect();
        add_tube(&mut out, (&points, &radii), (sides, uv_map), &mesh.faces[f]);
    }
    out
}

/// Each point's ring direction (square to the strand), carried along it
/// without turning.
fn frames(points: &[DVec3]) -> Vec<(DVec3, DVec3)> {
    let n = points.len();
    let tangent = |i: usize| {
        let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)]);
        (b - a).normalize_or_zero()
    };
    let mut out = Vec::with_capacity(n);
    let mut t = tangent(0);
    if t.length_squared() < TINY {
        t = DVec3::Y;
    }
    let mut side = t.any_orthonormal_vector();
    for i in 0..n {
        let next = tangent(i);
        if next.length_squared() > TINY {
            side = DQuat::from_rotation_arc(t, next) * side;
            side = (side - next * next.dot(side)).normalize_or(next.any_orthonormal_vector());
            t = next;
        }
        out.push((side, t.cross(side)));
    }
    out
}

/// Adds one tube round `points` (with `radii`) to `out`, its polygons
/// copying `template`'s material and part.
fn add_tube(
    out: &mut Mesh,
    (points, radii): (&[DVec3], &[f64]),
    (sides, uv_map): (u32, &str),
    template: &crate::Face,
) {
    let first = out.vertices.len() as u32;
    let frames = frames(points);
    for (i, (p, (side, other))) in points.iter().zip(&frames).enumerate() {
        for k in 0..sides {
            let angle = std::f64::consts::TAU * f64::from(k) / f64::from(sides);
            let ring = *side * angle.cos() + *other * angle.sin();
            out.vertices.push(*p + ring * radii[i]);
        }
    }
    let last = (points.len() - 1).max(1) as f64;
    for i in 0..points.len() as u32 - 1 {
        for k in 0..sides {
            let k1 = (k + 1) % sides;
            let at = |i: u32, k: u32| first + i * sides + k;
            let ids = vec![at(i, k), at(i, k1), at(i + 1, k1), at(i + 1, k)];
            crate::vertex_commands::append_face(out, ids, None);
            let f = out.faces.len() - 1;
            let face = &mut out.faces[f];
            (face.material, face.part, face.smooth) = (template.material, template.part, true);
            if let Some(rows) = out.uv_maps.get_mut(uv_map) {
                let (u0, u1) = (f64::from(k), f64::from(k + 1));
                let (v0, v1) = (f64::from(i) / last, f64::from(i + 1) / last);
                let s = f64::from(sides);
                rows[f] = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
                    .map(|(u, v)| Some(DVec2::new(u / s, v)))
                    .to_vec();
            }
        }
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(Typed::<StrandTubesOp>::new(
        ID,
        "Strand Tubes",
        "Curves",
        false,
        vec![
            count("sides", "Sides", FEWEST_SIDES, MOST_SIDES),
            distance("width", "Width"),
            Field::new("widthScale", "Width Scale", FieldKind::Percent),
            Field::new("uvMap", "UV Map", FieldKind::Text),
            check("keepStrands", "Keep Strands"),
        ],
    ))]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_stay_square_to_a_bending_strand() {
        let points: Vec<DVec3> = (0..20)
            .map(|i| {
                let a = f64::from(i) * 0.3;
                DVec3::new(a.cos(), f64::from(i) * 0.1, a.sin())
            })
            .collect();
        for (i, (side, other)) in frames(&points).iter().enumerate() {
            assert!((side.length() - 1.0).abs() < 1e-9 && (other.length() - 1.0).abs() < 1e-9);
            assert!(side.dot(*other).abs() < 1e-9, "point {i}");
        }
    }
}
