//! Viewport Properties: the Morph Cage rows and their commands (MCG-06..11).
use super::*;
use crate::view::morph_cage_look::{MorphCageLook, Switch};

const STYLE: &str = "morph_style";
const STYLES: [&str; 2] = ["Default", "Cage"];

/// A switch's three rows and their keys.
struct Keys {
    on: &'static str,
    color: &'static str,
    opacity: &'static str,
    label: &'static str,
    tip: &'static str,
}

const SWITCHES: [Keys; 3] = [
    Keys {
        on: "morph_shade",
        color: "morph_shade_color",
        opacity: "morph_shade_opacity",
        label: "Shade",
        tip: "Fill the morphed mesh, see-through",
    },
    Keys {
        on: "morph_wire",
        color: "morph_wire_color",
        opacity: "morph_wire_opacity",
        label: "Wireframe",
        tip: "Draw the morphed mesh's edges",
    },
    Keys {
        on: "morph_vector",
        color: "morph_vector_color",
        opacity: "morph_vector_opacity",
        label: "Vector",
        tip: "Draw a line from each moved point's old place to its new one",
    },
];

/// Rows kept 0 to 100 in the panel that take 0 to 1 in a command.
pub(super) const PERCENT_ROWS: [&str; 3] = [
    SWITCHES[0].opacity,
    SWITCHES[1].opacity,
    SWITCHES[2].opacity,
];

pub(super) const COMMANDS: &[(&str, &str)] = &[
    ("operandi.view3d.morphStyle", STYLE),
    ("operandi.view3d.morphShade", SWITCHES[0].on),
    ("operandi.view3d.morphShadeColor", SWITCHES[0].color),
    ("operandi.view3d.morphShadeOpacity", SWITCHES[0].opacity),
    ("operandi.view3d.morphWireframe", SWITCHES[1].on),
    ("operandi.view3d.morphWireframeColor", SWITCHES[1].color),
    ("operandi.view3d.morphWireframeOpacity", SWITCHES[1].opacity),
    ("operandi.view3d.morphVector", SWITCHES[2].on),
    ("operandi.view3d.morphVectorColor", SWITCHES[2].color),
    ("operandi.view3d.morphVectorOpacity", SWITCHES[2].opacity),
];

fn switches(look: &MorphCageLook) -> [Switch; 3] {
    [look.shade, look.wireframe, look.vector]
}

/// UIC-113/117: rows that don't count now stay in place, greyed.
pub(super) fn rows() -> Vec<Row> {
    let mut rows = vec![
        Row::choice(STYLE, "Drawing Style", &STYLES, 0)
            .tip("With a morph map selected. Cage: the mesh without the morph stays solid, and the morphed mesh shows over it; selecting and dragging work on the morphed one")
            .not_channel(),
    ];
    let cage = When::ChoiceIn(STYLE, vec![1]);
    for (keys, start) in SWITCHES.iter().zip(switches(&MorphCageLook::default())) {
        let on = When::All(vec![cage.clone(), When::Checked(keys.on)]);
        rows.extend([
            Row::check(keys.on, keys.label, start.on)
                .when(cage.clone())
                .tip(keys.tip)
                .not_channel(),
            Row::colour(
                keys.color,
                &format!("{} Color", keys.label),
                linear(start.color),
            )
            .when(on.clone())
            .not_channel(),
            Row::number(
                keys.opacity,
                &format!("{} Opacity", keys.label),
                Unit::Percent,
                f64::from(start.opacity),
            )
            .range(0., 100.)
            .when(on)
            .not_channel(),
        ]);
    }
    rows
}

pub(super) fn values(v: &mut Values, look: &MorphCageLook) {
    v.set(STYLE, Value::Choice(usize::from(look.cage)));
    for (keys, switch) in SWITCHES.iter().zip(switches(look)) {
        v.set(keys.on, Value::Bool(switch.on));
        v.set(keys.color, Value::Colour(linear(switch.color)));
        v.set(keys.opacity, Value::Number(f64::from(switch.opacity)));
    }
}

pub(super) fn apply(look: &mut MorphCageLook, values: &Values, k: &str) {
    if k == STYLE {
        look.cage = values.choice(k) == 1;
        return;
    }
    let all = [&mut look.shade, &mut look.wireframe, &mut look.vector];
    for (keys, switch) in SWITCHES.iter().zip(all) {
        if k == keys.on {
            switch.on = values.bool(k);
        } else if k == keys.color {
            switch.color = encoded(values.colour(k));
        } else if k == keys.opacity {
            switch.opacity = values.number(k).round().clamp(0., 100.) as u8;
        }
    }
}
