//! Triangulate as a Mesh Stack op (`poly.cdt.meshop.item`, beyond Modo;
//! the procedural form of Taz's triangulate kit, cdt_triangulate.rs): the
//! chosen polygons (all with none) split by Constrained Delaunay,
//! Conforming Delaunay or Convex Partitioning. Polygons it can't split
//! pass through unchanged.
use crate::cdt_triangulate::{
    EdgeSizeMode, QuadRule, TriangulateOptions, TriangulateType, triangulate_geometry,
};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TriangulateOp {
    /// 0 Constrained, 1 Conforming, 2 Convex Partitioning (by position).
    #[serde(rename = "type")]
    pub kind: u32,
    /// 0 Split 1 to 3, 1 Split 2 to 4, 2 Shortest, 3 Longest.
    pub quad: u32,
    /// 0 By Ratio, 1 By Length.
    pub edge: u32,
    #[serde(rename = "edgeScale")]
    pub edge_scale: f64,
    #[serde(rename = "edgeSize")]
    pub edge_size: f64,
    /// Radians, as every angle field of the stack.
    pub angle: f64,
}

impl Default for TriangulateOp {
    fn default() -> Self {
        let d = TriangulateOptions::default();
        Self {
            kind: 0,
            quad: 0,
            edge: 0,
            edge_scale: d.scale,
            edge_size: d.size,
            angle: d.min_angle.to_radians(),
        }
    }
}

impl TriangulateOp {
    fn options(&self) -> Result<TriangulateOptions> {
        let pick = |i: u32, n: usize, what: &str| {
            (i as usize)
                .lt(&n)
                .then_some(i as usize)
                .ok_or_else(|| format!("{what} must be 0 to {}", n - 1))
        };
        Ok(TriangulateOptions {
            kind: TriangulateType::ALL[pick(self.kind, 3, "Type")?],
            quad: QuadRule::ALL[pick(self.quad, 4, "Quad Rule")?],
            edge: EdgeSizeMode::ALL[pick(self.edge, 2, "Maximum Edge Size")?],
            scale: self.edge_scale,
            size: self.edge_size,
            min_angle: self.angle.to_degrees(),
        })
    }
}

impl TypedOp for TriangulateOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let options = self.options()?;
        let input = ctx.input;
        let chosen = ctx.chosen_or_all()?;
        if chosen.is_empty() || input.faces.is_empty() {
            return Ok(input.clone());
        }
        match triangulate_geometry(input, &chosen, &options) {
            Ok(outcome) => Ok(outcome.mesh),
            // Nothing it can split (only lines, or a selection of them).
            Err(e) if e.starts_with("Select polygons") => Ok(input.clone()),
            Err(e) => Err(e),
        }
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let choice = |key: &'static str, label: &'static str, names: &[&str]| {
        Field::new(
            key,
            label,
            FieldKind::Choice(names.iter().map(|n| (*n).to_owned().into()).collect()),
        )
    };
    vec![Arc::new(Typed::<TriangulateOp>::new(
        "poly.cdt.meshop.item",
        "CDT Triangulation",
        "Polygon",
        true,
        vec![
            choice(
                "type",
                "Type",
                &TriangulateType::ALL.map(TriangulateType::label),
            ),
            choice("quad", "Quad Rule", &QuadRule::ALL.map(QuadRule::label)),
            choice(
                "edge",
                "Maximum Edge Size",
                &EdgeSizeMode::ALL.map(EdgeSizeMode::label),
            ),
            Field::new("edgeScale", "Scale", FieldKind::Percent),
            Field::new("edgeSize", "Size", FieldKind::Distance),
            Field::new("angle", "Minimum Angle", FieldKind::Angle),
        ],
    ))]
}
