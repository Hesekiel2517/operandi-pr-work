//! Smooth Weight as a Mesh Stack op (`setvmap.smooth`, meshops-full-pass
//! 2026-12-16): blurs the weights of weight map Map Name, Count times.
//!
//! Provisional (GWO-Q5, the spec gives only the rows): each pass moves
//! every chosen point's weight towards the average of its neighbours'
//! weights by Weight (100% = all the way). Weighting Type picks the
//! neighbours: Polygon (points sharing a polygon) or Vertex (points
//! joined by an edge). A point with no weight reads as 0. Points that are
//! not chosen keep their weight but still count as neighbours. Map Type
//! is kept, not shown.
use crate::mesh_stack_builtin::{choice, count};
use crate::mesh_stack_tools::hidden;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::meshop_vertex_map_common::weight_map_name;
use crate::meshops::meshop_weight_common::{
    Connection, chosen_flags, dense, neighbours, write_weighted,
};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The most passes one op runs (as the Smooth op's Smoothing Iterations).
const MAX_PASSES: u32 = 10_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmoothWeightOp {
    #[serde(rename = "MapName")]
    pub map_name: String,
    #[serde(rename = "UseWeightContainer")]
    pub use_weight_container: u32,
    #[serde(rename = "Count")]
    pub count: u32,
    #[serde(rename = "Weight")]
    pub weight: f64,
    /// 0 Polygon, 1 Vertex.
    #[serde(rename = "WeightingType")]
    pub weighting_type: u32,
}
impl Default for SmoothWeightOp {
    fn default() -> Self {
        Self {
            map_name: String::new(),
            use_weight_container: 0,
            count: 1,
            weight: 1.,
            weighting_type: 0,
        }
    }
}

/// `weights` after `passes` blur passes of strength `amount` on the points
/// flagged in `chosen`.
pub(crate) fn blur(
    weights: &[f64],
    near: &[Vec<u32>],
    chosen: &[bool],
    passes: u32,
    amount: f64,
) -> Vec<f64> {
    let mut now = weights.to_vec();
    for _ in 0..passes {
        let before = now.clone();
        for (v, w) in now.iter_mut().enumerate() {
            let around = &near[v];
            if !chosen[v] || around.is_empty() {
                continue;
            }
            let avg = around.iter().map(|&n| before[n as usize]).sum::<f64>() / around.len() as f64;
            *w += (avg - *w) * amount;
        }
    }
    now
}

impl TypedOp for SmoothWeightOp {
    fn validate(&self) -> Result<()> {
        if !self.weight.is_finite() {
            return Err("Weight must be a number".into());
        }
        if self.count > MAX_PASSES {
            return Err(format!("Count must be at most {MAX_PASSES}"));
        }
        Connection::from_index(self.weighting_type, "Weighting Type").map(|_| ())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let how = Connection::from_index(self.weighting_type, "Weighting Type")?;
        let mut out = ctx.input.clone();
        let name = weight_map_name(&out, &self.map_name);
        if self.count == 0 {
            return Ok(out);
        }
        let chosen = chosen_flags(ctx);
        let after = blur(
            &dense(ctx.input, &name),
            &neighbours(ctx.input, how),
            &chosen,
            self.count,
            self.weight,
        );
        let new = after
            .into_iter()
            .enumerate()
            .filter(|(v, _)| chosen[*v])
            .map(|(v, w)| (v as u32, w))
            .collect();
        write_weighted(ctx, &mut out, &name, &new);
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<SmoothWeightOp>::new(
                "setvmap.smooth",
                "Smooth Weight",
                "Vertex Map",
                true,
                vec![
                    Field::new("MapName", "Map Name", FieldKind::Text),
                    count("Count", "Count", 0, MAX_PASSES),
                    Field::new("Weight", "Weight", FieldKind::Percent),
                    choice("WeightingType", "Weighting Type", &["Polygon", "Vertex"]),
                    hidden("UseWeightContainer"),
                ],
            )
            .with_falloff_weights(),
        )],
        SelElement::Point,
    )
}
