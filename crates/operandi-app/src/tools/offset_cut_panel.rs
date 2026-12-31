//! Offset Cut's Tool Properties (GitHub #928).
use crate::tool_form::ToolForm;
use crate::tools::live_fields::{check, dist, pick};
use crate::*;
use operandi_core::offset_cut::OffsetCutSides;

pub(crate) fn offset_cut_form(p: &Parameters, f: &mut ToolForm<Parameters>) {
    let one = p.offset_cut.sides == OffsetCutSides::One;
    f.field(
        dist(
            "offset_cut_width",
            "Width",
            |p| p.offset_cut.width,
            |p, v| p.offset_cut.width = v.max(0.),
        )
        .tip("How far the strip reaches from the seam, along the surface. Make it at least twice the bevel you want"),
    )
    .field(
        pick(
            "offset_cut_sides",
            "Sides",
            &[
                (OffsetCutSides::Both, "Both Sides"),
                (OffsetCutSides::One, "One Side"),
            ],
            |p| p.offset_cut.sides,
            |p, v| p.offset_cut.sides = v,
        )
        .tip("Both Sides: a strip on each side of the seam. One Side: only round the outside of the cut"),
    )
    .field(
        check(
            "offset_cut_flip",
            "Flip",
            |p| p.offset_cut.flip,
            |p, on| p.offset_cut.flip = on,
        )
        .enabled_if(one, "Only with One Side")
        .tip("Put the strip on the other side of the seam"),
    )
    .field(
        check(
            "offset_cut_even_points",
            "Even Points",
            |p| p.offset_cut.even_points,
            |p, on| p.offset_cut.even_points = on,
        )
        .enabled_if(!one, "Only with Both Sides: the other side would lose its points")
        .tip("Space the seam's points evenly where it curves, so a bevel has no slivers"),
    );
    f.note("Nothing selected uses the Boolean's seam. The seam stays selected, ready to bevel.");
}
