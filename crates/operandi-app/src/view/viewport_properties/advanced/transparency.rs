//! Advanced material transparency controls (UIC-113, UIC-115, UIC-117).
use super::*;
use advanced_view::{PeelDepth, Transparency, TransparencyMode};

const MODE: &str = "advanced_transparency";
const DEPTH: &str = "advanced_transparency_depth";
const LAYERS: &str = "advanced_transparency_layers";
const CULL: &str = "advanced_transparency_cull";

pub(super) const COMMANDS: [(&str, &str); 4] = [
    ("operandi.view3d.advancedTransparency", MODE),
    ("operandi.view3d.advancedTransparencyCull", CULL),
    ("operandi.view3d.advancedTransparencyDepth", DEPTH),
    ("operandi.view3d.advancedTransparencyLayers", LAYERS),
];

pub(super) fn apply(options: &mut Transparency, values: &Values, key: &str) {
    match key {
        MODE => options.mode = TransparencyMode::CHOICES[values.choice(key)].0,
        DEPTH => options.depth = PeelDepth::CHOICES[values.choice(key)].0,
        LAYERS => {
            options.layers = values.number(key).round().clamp(1., f64::from(u16::MAX)) as u16;
        }
        CULL => options.cull = values.bool(key),
        _ => {}
    }
}

pub(super) fn values(values: &mut Values, options: Transparency) {
    values.set(MODE, Value::Choice(options.mode.index()));
    values.set(DEPTH, Value::Choice(options.depth.index()));
    values.set(LAYERS, Value::Number(f64::from(options.layers.max(1))));
    values.set(CULL, Value::Bool(options.cull));
}

pub(super) fn rows(options: Transparency) -> [Row; 4] {
    let full = When::ChoiceIn(DETAIL, vec![Detail::Full.index()]);
    let correct = When::All(vec![
        full.clone(),
        When::ChoiceIn(MODE, vec![TransparencyMode::Correct.index()]),
    ]);
    [
        choice(
            MODE,
            "Material Transparency",
            TransparencyMode::CHOICES,
            options.mode.index(),
            "Draw glass as solid, use sorted objects, or use per-pixel depth peeling",
        )
        .when(full.clone()),
        choice(
            DEPTH,
            "Peeling Depth",
            PeelDepth::CHOICES,
            options.depth.index(),
            "Sort all layers or keep only the layers nearest the camera",
        )
        .when(correct.clone()),
        Row::number(
            LAYERS,
            "Peeling Layers",
            Unit::Count,
            f64::from(options.layers),
        )
        .range(1., f64::from(u16::MAX))
        .when(When::All(vec![
            correct,
            When::ChoiceIn(DEPTH, vec![PeelDepth::Shallow.index()]),
        ]))
        .not_channel(),
        Row::check(CULL, "Cull Transparent Back Faces", options.cull)
            .when(When::All(vec![
                full,
                When::ChoiceIn(
                    MODE,
                    vec![
                        TransparencyMode::Fast.index(),
                        TransparencyMode::Correct.index(),
                    ],
                ),
            ]))
            .not_channel(),
    ]
}
