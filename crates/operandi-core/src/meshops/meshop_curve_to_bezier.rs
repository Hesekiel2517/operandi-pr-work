//! Curve To Bezier as a Mesh Stack op (`curveToBezier`): turns one curve
//! of the mesh into a Bezier with a knot on every point. Measured spec
//! meshops-weight-poly-bezier-2026-12-16, WPB-CB-01..08. No Selection
//! input, no falloff.
//!
//! - Curve Index counts the Curve and Line polygons in polygon order from
//!   0; only that one is converted, and out of range does nothing. The
//!   source is removed and the Bezier goes at the end of the polygon
//!   list (CB-01).
//! - Each inner knot's handles lie along normalize(unit(K - Kprev) +
//!   unit(Knext - K)): in handle Tangent Length x In Tangent Scale back,
//!   out handle Tangent Length x Out Tangent Scale forward (CB-03, CB-04).
//!   A closed curve wraps round for every knot (CB-06).
//! - A Line becomes a Bezier with every handle on its knot (CB-07).
//!
//! Provisional: the end handles of an open curve point straight along
//! the end chord, which is only right for a straight row; the measured
//! rule is open (CB-Q1). The Tangent Normals input is not built (CB-Q2).
//! Bezier and B-Spline curves are not counted or converted (not
//! measured, CB-Q3).
use crate::curves::{CurveKind, bezier_points};
use crate::mesh_stack_builtin::count;
use crate::meshop_curve_common::{drop_faces, kind_of, points_of, push_curve};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, Result};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The highest Curve Index offered (as Curve Slice's Curve Index).
const MAX_INDEX: u32 = 100_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveToBezierOp {
    pub index: u32,
    /// Metres.
    pub length: f64,
    #[serde(rename = "inTanScale")]
    pub in_tan_scale: f64,
    #[serde(rename = "outTanScale")]
    pub out_tan_scale: f64,
}
impl Default for CurveToBezierOp {
    fn default() -> Self {
        Self {
            index: 0,
            length: 0.1,
            in_tan_scale: 1.,
            out_tan_scale: 1.,
        }
    }
}

/// The handle direction at a knot with neighbours `prev` and `next`: the
/// sum of the two unit chords (WPB-CB-03). With one neighbour, along that
/// chord (provisional, CB-Q1).
fn handle_dir(at: DVec3, prev: Option<DVec3>, next: Option<DVec3>) -> DVec3 {
    let into = prev.map_or(DVec3::ZERO, |p| (at - p).normalize_or_zero());
    let out_of = next.map_or(DVec3::ZERO, |q| (q - at).normalize_or_zero());
    (into + out_of).normalize_or_zero()
}

/// The Bezier anchors (in handle, knot, out handle) for knots `knots`.
pub(crate) fn anchors(knots: &[DVec3], closed: bool, inn: f64, out: f64) -> Vec<[DVec3; 3]> {
    let n = knots.len();
    (0..n)
        .map(|i| {
            let a = knots[i];
            let prev = match i {
                0 if closed => Some(knots[n - 1]),
                0 => None,
                _ => Some(knots[i - 1]),
            };
            let next = if i + 1 < n {
                Some(knots[i + 1])
            } else if closed {
                Some(knots[0])
            } else {
                None
            };
            let dir = handle_dir(a, prev, next);
            [a - dir * inn, a, a + dir * out]
        })
        .collect()
}

/// Polygon `f` is a curve this op converts: a Curve or a Line (CB-01).
fn convertible(mesh: &Mesh, f: usize) -> bool {
    mesh.is_polyline(f)
        && matches!(
            kind_of(mesh, f).0,
            CurveKind::Line | CurveKind::Curve { .. }
        )
}

impl TypedOp for CurveToBezierOp {
    fn validate(&self) -> Result<()> {
        let all = [self.length, self.in_tan_scale, self.out_tan_scale];
        if all.iter().all(|v| v.is_finite()) {
            Ok(())
        } else {
            Err("Tangent Length and the tangent scales must be numbers".into())
        }
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let mesh = ctx.input;
        let curves: Vec<usize> = (0..mesh.faces.len())
            .filter(|&f| convertible(mesh, f))
            .collect();
        let Some(&f) = curves.get(self.index as usize) else {
            return Ok(mesh.clone());
        };
        let (kind, closed) = kind_of(mesh, f);
        let knots = points_of(mesh, f);
        if knots.len() < 2 {
            return Ok(mesh.clone());
        }
        // A Line keeps every handle on its knot (WPB-CB-07).
        let length = if matches!(kind, CurveKind::Line) {
            0.
        } else {
            self.length
        };
        let inn = length * self.in_tan_scale;
        let out_len = length * self.out_tan_scale;
        let new = bezier_points(&anchors(&knots, closed, inn, out_len), closed);
        let mut out = mesh.clone();
        push_curve(&mut out, &new, CurveKind::Bezier, closed, Some(f));
        let out = drop_faces(&out, &[f].into_iter().collect())?;
        out.validate()?;
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(Typed::<CurveToBezierOp>::new(
        "curveToBezier",
        "Curve To Bezier",
        "Curves",
        false,
        vec![
            count("index", "Curve Index", 0, MAX_INDEX),
            Field::new("length", "Tangent Length", FieldKind::Distance),
            Field::new("inTanScale", "In Tangent Scale", FieldKind::Percent),
            Field::new("outTanScale", "Out Tangent Scale", FieldKind::Percent),
        ],
    ))]
}
