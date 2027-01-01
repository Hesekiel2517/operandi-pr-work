//! Set Edge Weight as a Mesh Stack op (`setvmap.subd.item`, TYPE-IDS.md):
//! gives the op's edges a subdivision weight, through the Edge Weight
//! tool's engine (`edge_crease_geometry`). Geometry is unchanged; 0
//! removes the edges' weights. With no Selection every edge is weighted.
//! A falloff multiplies the weight by the average of the edge's two ends,
//! and skips an edge with an end at 0 (MFO-30, MFO-31).
use crate::mesh_stack_tools::chosen_edges;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::topology::edge_key;
use crate::weight_map_values::FalloffShare;
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetEdgeWeightOp {
    /// 1.0 = 100%.
    #[serde(rename = "MapValue")]
    pub map_value: f64,
}
impl TypedOp for SetEdgeWeightOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let falloff = ctx.point_weights();
        let share = FalloffShare(falloff.as_deref());
        let mut edges = chosen_edges(ctx);
        edges.retain(|&(a, b)| share.point(a) != 0. && share.point(b) != 0.);
        if edges.is_empty() {
            return Ok(ctx.input.clone());
        }
        let mut out = crate::edge_crease_geometry(ctx.input, &edges, self.map_value, false)?;
        if falloff.is_some() {
            let chosen: BTreeSet<(u32, u32)> = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
            let creases = &mut out.attributes.creases;
            for c in creases.iter_mut() {
                if chosen.contains(&edge_key(c.a, c.b)) {
                    c.weight *= share.edge((c.a, c.b));
                }
            }
            // A weight of 0 is no weight, as with a Map Value of 0.
            creases.retain(|c| c.weight != 0.);
        }
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<SetEdgeWeightOp>::new(
                "setvmap.subd.item",
                "Set Edge Weight",
                "Vertex Map",
                true,
                vec![Field::new("MapValue", "Map Value", FieldKind::Percent)],
            )
            .with_falloff_weights(),
        )],
        SelElement::Edge,
    )
}
