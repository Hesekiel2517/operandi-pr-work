//! Bend++'s rows in Tool Properties (`operandi_core::bend_box`; the handles
//! are in `viewport/bend_box_view.rs`).
use crate::form::Unit;
use crate::live_fields::pick;
use crate::tool_form::{self as tf, ToolForm};
use crate::*;
use operandi_core::deformers::bend_rings::MOST_RINGS;
use operandi_core::{BendMode, BendOrigin, RingBlend};

const END_RING_STAYS: &str = "The rings on the box's ends stay there";
const TOO_MANY_RINGS: &str = "There is no room for another ring";

pub(crate) fn bend_box_form(p: &Parameters, f: &mut ToolForm<Parameters>) {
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
    )
    .field(
        tf::check(
            "showBox",
            "Show Box",
            |p: &Parameters| p.bend_box.show_box,
            |p, on| p.bend_box.show_box = on,
        )
        .tip("Draws the outline of the box round the mesh. The handles show either way"),
    );
    f.section("Rings", false, ring_items(p));
    // Under the rows a drag changes, so they stay under the pointer.
    if p.bend_box.may_fold() {
        f.error(
            "The mesh may fold through itself: bend it less, make the box longer or the rings smaller.",
        );
    }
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
    f.note("Drag the ball to bend and the bottom ring's arrow to turn the way it leans. A ring's green square makes the mesh there wider or narrower, and its arrow twists it. Double-click the curve to add a ring. A left or right drag anywhere else bends too.");
}

/// The rings: how many, then the current one's own values.
fn ring_items(p: &Parameters) -> Vec<tf::Item<Parameters>> {
    let rings = &p.bend_box.rings;
    let end = rings.is_end(rings.current);
    let mut rows: ToolForm<Parameters> = ToolForm::new();
    rows.field(
        tf::number(
            "ringCount",
            "Count",
            Unit::Count,
            |p: &Parameters| p.bend_box.rings.list.len() as f64,
            |p, v| {
                // Past a limit it stops there instead of refusing, as Loop
                // Slice's Current does.
                let count = v.round().clamp(2., MOST_RINGS as f64) as usize;
                p.bend_box.rings.set_count(count).map_err(|e| e.to_string())
            },
        )
        .tip("How many rings there are along the box. The two on its ends always stay"),
    )
    .field(
        tf::number(
            "ringCurrent",
            "Current",
            Unit::Count,
            |p: &Parameters| p.bend_box.rings.current as f64,
            |p, v| {
                let rings = &mut p.bend_box.rings;
                let last = (rings.list.len() - 1) as f64;
                rings.current = v.round().clamp(0., last) as usize;
                Ok(())
            },
        )
        .tip("The ring that Position, Size, Twist and Bend change; 0 is the bottom one"),
    )
    .buttons(vec![
        tf::Button::change("Add Ring", |p: &mut Parameters| {
            // Greyed when there is no room, so it can't be refused.
            let _ = p.bend_box.rings.add_in_widest_gap();
        })
        .tip("Puts a ring in the middle of the widest gap")
        .enabled_if(rings.list.len() < MOST_RINGS, TOO_MANY_RINGS),
        tf::Button::change("Remove Ring", |p: &mut Parameters| {
            let _ = p.bend_box.rings.remove();
        })
        .tip("Takes the current ring out")
        .enabled_if(!end, END_RING_STAYS),
    ])
    .field(
        tf::percent(
            "ringPosition",
            "Position",
            " %",
            |p: &Parameters| p.bend_box.rings.picked().at,
            |p, v| {
                let rings = &mut p.bend_box.rings;
                rings.slide(rings.current, v / 100.);
                Ok(())
            },
        )
        .tip("Where the current ring is, from the bottom of the box to the top")
        .enabled_if(!end, END_RING_STAYS),
    )
    .field(
        tf::percent(
            "ringSize",
            "Size",
            " %",
            |p: &Parameters| p.bend_box.rings.picked().size,
            |p, v| {
                p.bend_box.rings.picked_mut().size = v.max(0.) / 100.;
                Ok(())
            },
        )
        .tip("How wide the mesh is at the current ring; 100 % leaves it as it was"),
    )
    .field(
        tf::number(
            "ringTwist",
            "Twist",
            Unit::Angle,
            |p: &Parameters| p.bend_box.rings.picked().twist,
            |p, v| {
                p.bend_box.rings.picked_mut().twist = v;
                Ok(())
            },
        )
        .tip("How far the mesh turns at the current ring")
        .script_degrees(),
    )
    .field(
        tf::percent(
            "ringBend",
            "Bend",
            " %",
            |p: &Parameters| p.bend_box.rings.picked().bend,
            |p, v| {
                p.bend_box.rings.picked_mut().bend = v / 100.;
                Ok(())
            },
        )
        .tip("How much of Strength bends the mesh at the current ring; 0 % is straight there"),
    )
    .field(
        pick(
            "ringBlend",
            "Blend",
            &[
                (RingBlend::Smooth, "Smooth"),
                (RingBlend::Straight, "Straight"),
            ],
            |p| p.bend_box.rings.blend,
            |p, blend| p.bend_box.rings.blend = blend,
        )
        .tip("How size, twist and bend go from ring to ring. Smooth is rounded and never goes past a ring's own value"),
    );
    rows.items
}
