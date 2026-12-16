//! Remap Weight as a Mesh Stack op (`setvmap.remap`, meshops-full-pass
//! 2026-12-16): maps the weights of weight map Map Name from the input
//! range (Input Minimum..Maximum) onto the output range (Output
//! Minimum..Maximum), writing them to Target Map (Map Name when blank).
//!
//! Provisional (GWO-Q4, the spec gives only the rows): the mapping is a
//! straight line, and weights outside the input range are held at its
//! ends. Automatic Input Min / Max take the lowest / highest weight among
//! the chosen points instead of the typed value. Only points that have a
//! weight in Map Name are remapped. Target Map Type, Falloff Type and Use
//! Inputs are kept, not shown.
use crate::mesh_stack_builtin::check;
use crate::mesh_stack_tools::hidden;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, SelElement, Typed, TypedOp};
use crate::meshop_vertex_map_common::{chosen_points, weight_map_name};
use crate::meshops::meshop_weight_common::write_weighted;
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemapWeightOp {
    #[serde(rename = "MapName")]
    pub map_name: String,
    #[serde(rename = "TargetMap")]
    pub target_map: String,
    #[serde(rename = "UseWeightContainer")]
    pub use_weight_container: u32,
    #[serde(rename = "TargetUseWeightContainer")]
    pub target_use_weight_container: u32,
    #[serde(rename = "falloffType")]
    pub falloff_type: u32,
    #[serde(rename = "useInputs")]
    pub use_inputs: u32,
    #[serde(rename = "inputMin")]
    pub input_min: f64,
    #[serde(rename = "inputMax")]
    pub input_max: f64,
    #[serde(rename = "outputMin")]
    pub output_min: f64,
    #[serde(rename = "outputMax")]
    pub output_max: f64,
    #[serde(rename = "autoMin")]
    pub auto_min: bool,
    #[serde(rename = "autoMax")]
    pub auto_max: bool,
}
impl Default for RemapWeightOp {
    fn default() -> Self {
        Self {
            map_name: String::new(),
            target_map: String::new(),
            use_weight_container: 0,
            target_use_weight_container: 0,
            falloff_type: 0,
            use_inputs: 0,
            input_min: 0.,
            input_max: 1.,
            output_min: 0.,
            output_max: 1.,
            auto_min: false,
            auto_max: false,
        }
    }
}

/// `w` mapped from `lo..hi` onto `out_lo..out_hi`, held at the ends. An
/// empty input range maps everything at or above it to the output top.
pub(crate) fn remap(w: f64, (lo, hi): (f64, f64), (out_lo, out_hi): (f64, f64)) -> f64 {
    let t = if hi == lo {
        if w >= lo { 1. } else { 0. }
    } else {
        ((w - lo) / (hi - lo)).clamp(0., 1.)
    };
    out_lo + (out_hi - out_lo) * t
}

impl TypedOp for RemapWeightOp {
    fn validate(&self) -> Result<()> {
        let all = [
            self.input_min,
            self.input_max,
            self.output_min,
            self.output_max,
        ];
        if all.iter().all(|v| v.is_finite()) {
            Ok(())
        } else {
            Err("The input and output ranges must be numbers".into())
        }
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let mut out = ctx.input.clone();
        let name = weight_map_name(&out, &self.map_name);
        let Some(source) = ctx.input.attributes.point_weights.get(&name) else {
            return Ok(out);
        };
        let had: Vec<(u32, f64)> = chosen_points(ctx)
            .into_iter()
            .filter_map(|v| source.get(&v).map(|&w| (v, w)))
            .collect();
        if had.is_empty() {
            return Ok(out);
        }
        let lowest = had.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let highest = had.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        let lo = if self.auto_min {
            lowest
        } else {
            self.input_min
        };
        let hi = if self.auto_max {
            highest
        } else {
            self.input_max
        };
        let output = (self.output_min, self.output_max);
        let new: BTreeMap<u32, f64> = had
            .into_iter()
            .map(|(v, w)| (v, remap(w, (lo, hi), output)))
            .collect();
        let target = match self.target_map.trim() {
            "" => name,
            t => t.to_owned(),
        };
        write_weighted(ctx, &mut out, &target, &new);
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<RemapWeightOp>::new(
                "setvmap.remap",
                "Remap Weight",
                "Vertex Map",
                true,
                vec![
                    Field::new("MapName", "Map Name", FieldKind::Text),
                    Field::new("TargetMap", "Target Map", FieldKind::Text),
                    Field::new("inputMin", "Input Minimum", FieldKind::Number),
                    Field::new("inputMax", "Input Maximum", FieldKind::Number),
                    Field::new("outputMin", "Output Minimum", FieldKind::Number),
                    Field::new("outputMax", "Output Maximum", FieldKind::Number),
                    check("autoMin", "Automatic Input: Min"),
                    check("autoMax", "Automatic Input: Max"),
                    hidden("UseWeightContainer"),
                    hidden("TargetUseWeightContainer"),
                    hidden("falloffType"),
                    hidden("useInputs"),
                ],
            )
            .with_falloff_weights(),
        )],
        SelElement::Point,
    )
}
