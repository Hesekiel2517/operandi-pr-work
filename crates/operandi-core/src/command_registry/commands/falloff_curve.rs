//! Script the Curve shape for tool layers and Mesh Stack falloff items.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script(
        "operandi.falloff.setCurve",
        Tools,
        "Sets a falloff layer's Curve keys.",
    )
    .operandi()
    .undo()
    .headless(
        "Choose Shape Curve and replace its keys in one undo step.",
        &[
            jreq(
                "keys",
                "array",
                "Ordered [position, weight] pairs from position 0 to 1.",
            ),
            jopt(
                "layer",
                "integer",
                "Layer index. 0 is the first layer and the default.",
            ),
            jopt(
                "falloff",
                "integer",
                "Mesh Stack falloff item ID. Omit for a tool falloff.",
            ),
        ],
    )
    .example("operandi.falloff.setCurve keys:{[[0,1],[0.5,0.8],[1,0]]}"),
    script(
        "operandi.falloff.getCurve",
        Tools,
        "Reads a falloff layer's Curve keys.",
    )
    .operandi()
    .quiet()
    .headless(
        "Read the Curve's keys as ordered [position, weight] pairs.",
        &[
            jopt(
                "layer",
                "integer",
                "Layer index. 0 is the first layer and the default.",
            ),
            jopt(
                "falloff",
                "integer",
                "Mesh Stack falloff item ID. Omit for a tool falloff.",
            ),
        ],
    ),
];
