//! Bend++'s rows in Tool Properties (`operandi_core::bend_box`; the handles
//! are in `viewport/deform_box_view.rs`).
use crate::form::Unit;
use crate::live_fields::pick;
use crate::tool_form::{self as tf, ToolForm};
use crate::*;
use operandi_core::{BendMode, BendOrigin};

pub(crate) fn bend_box_form(f: &mut ToolForm<Parameters>) {
    f.field(
        tf::number(
            "strength",
            "Strength",
            Unit::Angle,
            |p: &Parameters| p.bend_box.strength,
            |p, v| {
                p.bend_box.strength = v;
                Ok(())
            },
        )
        .tip("How far the box turns from one end to the other")
        .script_degrees(),
    )
    .field(
        tf::number(
            "direction",
            "Direction",
            Unit::Angle,
            |p: &Parameters| p.bend_box.direction,
            |p, v| {
                p.bend_box.direction = v;
                Ok(())
            },
        )
        .tip("The way it bends, as a turn round the box's Axis")
        .script_degrees(),
    )
    .field(
        pick(
            "bendMode",
            "Mode",
            &[
                (BendMode::Limited, "Limited"),
                (BendMode::WithinBox, "Within Box"),
                (BendMode::Unlimited, "Unlimited"),
            ],
            |p| p.bend_box.mode,
            |p, mode| p.bend_box.mode = mode,
        )
        .tip("Limited bends the part between the box's ends and the rest follows along. Within Box bends only what is in the box. Unlimited bends everything"),
    )
    .field(
        pick(
            "bendOrigin",
            "Origin",
            &[
                (BendOrigin::Bottom, "Bottom"),
                (BendOrigin::Top, "Top"),
                (BendOrigin::CenterC, "Center C-Shape"),
                (BendOrigin::CenterS, "Center S-Shape"),
            ],
            |p| p.bend_box.origin,
            |p, origin| p.bend_box.origin = origin,
        )
        .tip("Where the bend starts: the part that stays where it is"),
    )
    .field(
        tf::segments(
            "bendAxis",
            "Axis",
            &[(0, "X"), (1, "Y"), (2, "Z")],
            |p: &Parameters| p.bend_box.area.axis,
            |p, axis| p.bend_box.area.axis = axis,
        )
        .tip("The side of the box that bends; it starts on the longest one"),
    );
    let size = tf::vector(
        "boxSize",
        "Size",
        Unit::Distance,
        |p: &Parameters| p.bend_box.area.size,
        |p, axis, v| {
            let mut area = p.bend_box.area;
            area.size[axis] = v;
            area.validate()?;
            p.bend_box.area = area;
            Ok(())
        },
    );
    let center = tf::vector(
        "boxCenter",
        "Center",
        Unit::Distance,
        |p: &Parameters| p.bend_box.area.center,
        |p, axis, v| {
            p.bend_box.area.center[axis] = v;
            Ok(())
        },
    );
    f.section(
        "Box",
        true,
        size.into_iter()
            .chain(center)
            .map(|row| tf::Item::Field(Box::new(row)))
            .collect(),
    );
    f.buttons(vec![
        tf::Button::command("Fit to Selection", Command::FitDeformBox)
            .tip("Puts the box back round the selection, or the whole mesh with nothing selected"),
    ]);
    f.note("Drag the ball to bend, the ring to turn the way it leans, and the square ends to set which part bends. A left or right drag anywhere else bends too.");
}
