//! Curve To Bezier as a Mesh Stack op (`curveToBezier`, meshops-full-pass
//! 2026-12-16): turns one curve of the mesh into a Bezier curve whose
//! knots are the curve's own points, with handles of a set length. It has
//! no Selection input. Unlike Curve Convert (which keeps the drawn shape
//! exactly), the knots stay where the points were and the handles are
//! made fresh, so a straight line becomes a smooth Bezier through its
//! corners.
//!
//! Provisional (CTB-Q1, the spec gives only the rows): Curve Index counts
//! the mesh's curves and lines (0 = the first); no such curve leaves the
//! mesh as it was. Each knot's two handles lie on the line through its
//! neighbours (the end knots of an open curve point at their one
//! neighbour), the in handle Tangent Length times the In Tangent Scale
//! back, the out handle Tangent Length times Out Tangent Scale forward (labels are ours; the spec gives none). A
//! curve that is already a Bezier keeps its knots and gets new handles the
//! same way. The new curve takes the old one's place at the end of the
//! element list, with its material and part.
use crate::curve_convert::CurveType;
use crate::curves::{CurveKind, bezier_anchors, bezier_points};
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

/// The Bezier anchors (in handle, knot, out handle) for knots `knots`.
pub(crate) fn anchors(knots: &[DVec3], closed: bool, inn: f64, out: f64) -> Vec<[DVec3; 3]> {
    let n = knots.len();
    (0..n)
        .map(|i| {
            let a = knots[i];
            let prev = if i > 0 {
                Some(knots[i - 1])
            } else if closed {
                Some(knots[n - 1])
            } else {
                None
            };
            let next = if i + 1 < n {
                Some(knots[i + 1])
            } else if closed {
                Some(knots[0])
            } else {
                None
            };
            let dir = match (prev, next) {
                (Some(p), Some(q)) => q - p,
                (None, Some(q)) => q - a,
                (Some(p), None) => a - p,
                (None, None) => DVec3::ZERO,
            }
            .normalize_or_zero();
            [a - dir * inn, a, a + dir * out]
        })
        .collect()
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
            .filter(|&f| mesh.is_polyline(f))
            .collect();
        let Some(&f) = curves.get(self.index as usize) else {
            return Ok(mesh.clone());
        };
        let (kind, closed) = kind_of(mesh, f);
        let points = points_of(mesh, f);
        let knots: Vec<DVec3> = if CurveType::of(kind) == Some(CurveType::Bezier) {
            bezier_anchors(&points, closed)
                .iter()
                .map(|a| a[1])
                .collect()
        } else {
            points
        };
        if knots.len() < 2 {
            return Ok(mesh.clone());
        }
        let inn = self.length * self.in_tan_scale;
        let out_len = self.length * self.out_tan_scale;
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
