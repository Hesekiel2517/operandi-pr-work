//! Grow Weight as a Mesh Stack op (`setvmap.grow`, meshops-full-pass
//! 2026-12-16): spreads the weights of weight map Map Name out to the
//! neighbouring points, ring by ring, for Steps rings (Grow), or eats into
//! them from the unweighted side (Shrink).
//!
//! Provisional (GWO-Q1, the spec gives only the rows): a point counts as
//! weighted when its weight is above Start Threshold. Each ring out from
//! the weighted points takes the weight of the ring before it times a
//! factor: Linear 1 (a fractional last step gives that fraction), Gradient
//! fading evenly to 0 over Steps + 1 rings, Linear Gradient holding 1 for
//! the first Falloff Start Percent of the steps and then fading. A point
//! keeps its own weight where that is higher (Grow) or lower (Shrink).
//! Only the chosen points change. Flood Border, Border Map Name, Save
//! Step Map and Map Type are kept, not shown.
use crate::mesh_stack_builtin::choice;
use crate::mesh_stack_tools::hidden;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::meshop_vertex_map_common::weight_map_name;
use crate::meshops::meshop_weight_common::{
    Connection, chosen_flags, dense, neighbours, write_weighted,
};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrowWeightOp {
    #[serde(rename = "Steps")]
    pub steps: f64,
    #[serde(rename = "MapName")]
    pub map_name: String,
    #[serde(rename = "BorderMapName")]
    pub border_map_name: String,
    #[serde(rename = "BreakBorder")]
    pub break_border: bool,
    /// 0 Shrink, 1 Grow.
    #[serde(rename = "GrowShrink")]
    pub grow_shrink: u32,
    #[serde(rename = "UseWeightContainer")]
    pub use_weight_container: u32,
    /// 0 Polygon, 1 Vertex.
    #[serde(rename = "connectedVerts")]
    pub connected_verts: u32,
    #[serde(rename = "StartFalloff")]
    pub start_falloff: f64,
    #[serde(rename = "HighWeightThreshhold")]
    pub high_weight_threshold: f64,
    #[serde(rename = "SaveStepMap")]
    pub save_step_map: bool,
    /// 0 Gradient, 1 Linear, 2 Linear Gradient.
    #[serde(rename = "GrowMethod")]
    pub grow_method: u32,
}
impl Default for GrowWeightOp {
    fn default() -> Self {
        Self {
            steps: 0.,
            map_name: String::new(),
            border_map_name: String::new(),
            break_border: false,
            grow_shrink: 1,
            use_weight_container: 0,
            connected_verts: 0,
            start_falloff: 0.,
            high_weight_threshold: 0.,
            save_step_map: false,
            grow_method: 1,
        }
    }
}

/// How each ring's weight is scaled (Method).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Method {
    Gradient,
    Linear,
    LinearGradient,
}

impl GrowWeightOp {
    fn method(&self) -> Result<Method> {
        match self.grow_method {
            0 => Ok(Method::Gradient),
            1 => Ok(Method::Linear),
            2 => Ok(Method::LinearGradient),
            _ => Err("Method must be 0 (Gradient), 1 (Linear) or 2 (Linear Gradient)".into()),
        }
    }

    /// The share of the spreading weight that ring `d` (1 = next to the
    /// weighted points) gets.
    fn factor(&self, method: Method, d: usize) -> f64 {
        let d = d as f64;
        let steps = self.steps;
        match method {
            Method::Linear => (steps - (d - 1.)).clamp(0., 1.),
            Method::Gradient => (1. - d / (steps + 1.)).max(0.),
            Method::LinearGradient => {
                let hold = self.start_falloff.clamp(0., 1.) * steps;
                if d <= hold {
                    1.
                } else {
                    (1. - (d - hold) / (steps + 1. - hold)).max(0.)
                }
            }
        }
    }
}

impl TypedOp for GrowWeightOp {
    fn validate(&self) -> Result<()> {
        if !self.steps.is_finite() || self.steps < 0. {
            return Err("Steps must be 0 or more".into());
        }
        if !self.start_falloff.is_finite() || !self.high_weight_threshold.is_finite() {
            return Err("Falloff Start Percent and Start Threshold must be numbers".into());
        }
        if self.grow_shrink > 1 {
            return Err("Grow / Shrink must be 0 (Shrink) or 1 (Grow)".into());
        }
        Connection::from_index(self.connected_verts, "Connection Type")?;
        self.method().map(|_| ())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let method = self.method()?;
        let how = Connection::from_index(self.connected_verts, "Connection Type")?;
        let mut out = ctx.input.clone();
        let name = weight_map_name(&out, &self.map_name);
        let rings = self.steps.ceil() as usize;
        if rings == 0 {
            return Ok(out);
        }
        let weights = dense(ctx.input, &name);
        let grow = self.grow_shrink == 1;
        let new = spread(
            &Spread {
                weights: &weights,
                near: &neighbours(ctx.input, how),
                chosen: &chosen_flags(ctx),
                threshold: self.high_weight_threshold,
                grow,
                rings,
            },
            |d| self.factor(method, d),
        );
        write_weighted(ctx, &mut out, &name, &new);
        Ok(out)
    }
}

/// What one spread reads.
struct Spread<'a> {
    weights: &'a [f64],
    near: &'a [Vec<u32>],
    chosen: &'a [bool],
    threshold: f64,
    /// Grow spreads high weights out; Shrink spreads low ones in.
    grow: bool,
    rings: usize,
}

/// Ring by ring out from the seed points (weighted ones for Grow,
/// unweighted ones for Shrink), the new weight of each chosen point the
/// spread reaches. Each ring carries the strongest (Grow: highest,
/// Shrink: lowest) weight of the ring before it.
fn spread(s: &Spread, factor: impl Fn(usize) -> f64) -> BTreeMap<u32, f64> {
    let is_seed = |w: f64| (w > s.threshold) == s.grow;
    let better = |a: f64, b: f64| if s.grow { a.max(b) } else { a.min(b) };
    let mut carried: Vec<Option<f64>> =
        s.weights.iter().map(|&w| is_seed(w).then_some(w)).collect();
    let mut front: Vec<u32> = (0..s.weights.len() as u32)
        .filter(|&v| carried[v as usize].is_some())
        .collect();
    let mut out = BTreeMap::new();
    for d in 1..=s.rings {
        let mut next: BTreeMap<u32, f64> = BTreeMap::new();
        for &v in &front {
            let from = carried[v as usize].unwrap_or_default();
            for &n in &s.near[v as usize] {
                if carried[n as usize].is_none() {
                    let e = next.entry(n).or_insert(from);
                    *e = better(*e, from);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        let f = factor(d);
        for (&n, &from) in &next {
            carried[n as usize] = Some(from);
            if !s.chosen[n as usize] {
                continue;
            }
            let own = s.weights[n as usize];
            let reached = own + (from - own) * f;
            out.insert(n, better(own, reached));
        }
        front = next.into_keys().collect();
    }
    out
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<GrowWeightOp>::new(
                "setvmap.grow",
                "Grow Weight",
                "Vertex Map",
                true,
                vec![
                    Field::new("MapName", "Map Name", FieldKind::Text),
                    choice("GrowShrink", "Grow / Shrink", &["Shrink", "Grow"]),
                    Field::new("Steps", "Steps", FieldKind::Number),
                    choice(
                        "GrowMethod",
                        "Method",
                        &["Gradient", "Linear", "Linear Gradient"],
                    ),
                    Field::new("StartFalloff", "Falloff Start Percent", FieldKind::Percent),
                    Field::new(
                        "HighWeightThreshhold",
                        "Start Threshold",
                        FieldKind::Percent,
                    ),
                    choice("connectedVerts", "Connection Type", &["Polygon", "Vertex"]),
                    hidden("BorderMapName"),
                    hidden("BreakBorder"),
                    hidden("SaveStepMap"),
                    hidden("UseWeightContainer"),
                ],
            )
            .with_falloff_weights(),
        )],
        SelElement::Point,
    )
}
