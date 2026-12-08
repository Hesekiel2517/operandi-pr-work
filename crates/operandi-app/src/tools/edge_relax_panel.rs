//! Edge Relax's Tool Properties (ME-T06, AL2-04, ER-10, ER-11). Field keys
//! are the reference's attribute names, so `tool.attr edge.relax tension
//! 0.5` reaches them.
use crate::tool_form::{self as tf, ToolForm};
use crate::tools::live_fields::{dist, pick, whole};
use crate::*;
use operandi_core::edge_relax::{PropagateShape, PropagateSide};

/// Most parallel rows Propagate reaches on each side.
const MAX_PROPAGATE: f64 = 1000.;
/// Why Convergence and Arc Approximation are greyed (UIC-117).
const NOT_MEASURED: &str = "Not measured yet: no visible effect in the measured cases";

/// Edge Relax's fields.
pub(crate) fn edge_relax_form(p: &Parameters, f: &mut ToolForm<Parameters>) {
    f.field(dist("shift", "Offset", |p| p.shift, |p, v| p.shift = v))
        .field(
            tf::percent(
                "tension",
                "Tension",
                " %",
                |p: &Parameters| p.edge_relax.tension,
                |p, v| {
                    p.edge_relax.tension = v / 100.;
                    Ok(())
                },
            )
            .tip("How round the relaxed curve bulges; 0 % lays the points on a straight line"),
        )
        .field(
            tf::percent(
                "depth",
                "Depth",
                " %",
                |p: &Parameters| p.edge_relax.depth,
                |p, v| {
                    p.edge_relax.depth = v / 100.;
                    Ok(())
                },
            )
            .tip("Scales the bulge together with Tension"),
        );
    propagate_fields(p.edge_relax.propagate > 0, f);
    f.unbuilt("Convergence", "off", NOT_MEASURED)
        .unbuilt("Arc Approximation", "off", NOT_MEASURED)
        .note("Select a bevel's edges and one edge on either side, or a chain of three or more edges.");
}

/// Propagate and the three options that shape it (ER-11). UIC-92: they're
/// greyed in place while Propagate is 0.
fn propagate_fields(on: bool, f: &mut ToolForm<Parameters>) {
    let off = "Set Propagate above 0 first";
    f.field(
        whole(
            "propagate",
            "Propagate",
            (0., MAX_PROPAGATE),
            "Propagate is a whole number of rows, 0 or more",
            |p| p.edge_relax.propagate as f64,
            |p, n| p.edge_relax.propagate = n,
        )
        .tip("Also relax this many parallel rows beside the chain, each as its own chain"),
    );
    f.field(
        pick(
            "propside",
            "Propagate Side",
            &[
                (PropagateSide::Both, "Both"),
                (PropagateSide::Positive, "Positive"),
                (PropagateSide::Negative, "Negative"),
            ],
            |p| p.edge_relax.side,
            |p, s| p.edge_relax.side = s,
        )
        .enabled_if(on, off),
    )
    .field(
        tf::percent(
            "propscale",
            "Propagate Scale",
            " %",
            |p: &Parameters| p.edge_relax.propagate_scale,
            |p, v| {
                p.edge_relax.propagate_scale = v / 100.;
                Ok(())
            },
        )
        .tip("Strength of the last propagated row; the first is always full")
        .enabled_if(on, off),
    )
    .field(
        pick(
            "shape",
            "Shape",
            &[
                (PropagateShape::Smooth, "Smooth"),
                (PropagateShape::Linear, "Linear"),
            ],
            |p| p.edge_relax.shape,
            |p, s| p.edge_relax.shape = s,
        )
        .enabled_if(on, off),
    );
}
