//! Jitter Weight as a Mesh Stack op (`setvmap.jitter`, meshops-full-pass
//! 2026-12-16): gives each chosen point a random weight in weight map Map
//! Name (made when missing).
//!
//! Provisional (GWO-Q3, the spec has no Amount row): each point's new
//! weight is a repeatable random value from 0% to 100%, picked from Seed
//! and the point's number only (Operandi's own numbers, like Jitter's
//! DP-02), so the same Seed always gives the same weights. A falloff
//! blends from the old weight towards it. Map Type is kept, not shown.
use crate::mesh_stack_builtin::count;
use crate::mesh_stack_tools::hidden;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::meshop_vertex_map_common::{chosen_points, weight_map_name};
use crate::meshops::meshop_weight_common::write_weighted;
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JitterWeightOp {
    #[serde(rename = "Seed")]
    pub seed: u32,
    #[serde(rename = "MapName")]
    pub map_name: String,
    #[serde(rename = "UseWeightContainer")]
    pub use_weight_container: u32,
}
impl Default for JitterWeightOp {
    fn default() -> Self {
        Self {
            seed: 1,
            map_name: String::new(),
            use_weight_container: 0,
        }
    }
}

/// Point `v`'s random weight for `seed`, in [0, 1).
pub(crate) fn jitter_weight(seed: u32, v: u32) -> f64 {
    crate::vertex_map_texture::random01((u64::from(seed) << 32) | u64::from(v))
}

impl TypedOp for JitterWeightOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let mut out = ctx.input.clone();
        let name = weight_map_name(&out, &self.map_name);
        let new = chosen_points(ctx)
            .into_iter()
            .map(|v| (v, jitter_weight(self.seed, v)))
            .collect();
        write_weighted(ctx, &mut out, &name, &new);
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<JitterWeightOp>::new(
                "setvmap.jitter",
                "Jitter Weight",
                "Vertex Map",
                true,
                vec![
                    Field::new("MapName", "Map Name", FieldKind::Text),
                    count("Seed", "Seed", 0, u32::MAX),
                    hidden("UseWeightContainer"),
                ],
            )
            .with_falloff_weights(),
        )],
        SelElement::Point,
    )
}
