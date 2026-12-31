//! Environments of an LXO scene: each environment item, its material and
//! the pictures and patterns above it. `texture_import.rs` converts the
//! layers, as it does for surfaces.
use super::phase1::{RawItem, number, text};
use super::shading_import::{Children, children_of_item, layer_name, left_out, report_inside};
use super::texture_import::{self, Made, Source, preset_item};
use super::{Control, Report, Result, Value};
use crate::environment::{
    ENVIRONMENT_EFFECTS, ENVIRONMENT_LAYER_IDS, ENVIRONMENT_MATERIAL_NAME, Environment,
    EnvironmentMaterial, EnvironmentMaterialLayer, EnvironmentType,
};
use crate::preset::lxp::{blend_mode, layer_of};
use crate::shader_tree::{
    ImageSettings, Layer, Node, NodeId, NodeKind, Projection, TextureEffect, TextureSource,
};
use std::collections::BTreeMap;

const ENVIRONMENT: &str = "environment";
const MATERIAL: &str = "envMaterial";
/// The Shader Tree folder that holds the environments, by its tag.
const FOLDER: &str = "shaderFolder";
const FOLDER_TAG: &str = "CUE ";
const ENVIRONMENTS_FOLDER: &str = "envShaders";
const FOLDER_GRAPH: &str = "localShader";
/// The effect of an environment's own colour layers. An empty effect means
/// the same (environments spec, section 5).
const SKY_EFFECT: &str = "envColor";

/// One environment, ready to join the scene.
pub(super) struct Imported {
    pub(super) name: String,
    pub(super) environment: Environment,
}

/// The file's environments, lowest first, and the layers that came in
/// (file item to layer id) for the report.
#[derive(Default)]
pub(super) struct Environments {
    pub(super) list: Vec<Imported>,
    pub(super) nodes: BTreeMap<u32, NodeId>,
}

/// The environments, lowest first: the order of the links from the Shader
/// Tree's Environments folder. Those without a link lie below the rest, the
/// first in the file on top (LEV-60, 61).
fn bottom_to_top(items: &BTreeMap<u32, RawItem>) -> Vec<&RawItem> {
    let folder = items.values().find(|i| {
        i.kind == FOLDER
            && i.tags
                .get(FOLDER_TAG)
                .is_some_and(|t| t == ENVIRONMENTS_FOLDER)
    });
    let linked: Vec<u32> = (folder.into_iter())
        .flat_map(|f| &f.links)
        .filter(|(graph, ..)| graph == FOLDER_GRAPH)
        .map(|(_, target, _)| *target)
        .collect();
    let mut found: Vec<&RawItem> = items.values().filter(|i| i.kind == ENVIRONMENT).collect();
    found.sort_by_key(|item| {
        let place = linked.iter().rposition(|id| *id == item.id);
        (place, std::cmp::Reverse(item.order))
    });
    found
}

/// Reads the environments, taking their layers out of `children`.
pub(super) fn build(
    items: &BTreeMap<u32, RawItem>,
    children: &mut Children<'_>,
    source: &Source,
    made: &mut Made,
    report: &mut Report,
    c: &mut Control<'_>,
) -> Result<Environments> {
    let found = bottom_to_top(items);
    let mut out = Environments::default();
    let mut next = ENVIRONMENT_LAYER_IDS + 1;
    let mut notes = Vec::new();
    for item in found {
        c.check("environments")?;
        let layers = children_of_item(children, item.id);
        let (at, material) = material_of(&layers, source, report);
        let mut environment = Environment::new(EnvironmentMaterialLayer {
            id: next,
            ..material
        });
        next += 1;
        item_settings(source.settled(item), &mut environment);
        for (place, layer) in layers.iter().enumerate() {
            if layer.kind == MATERIAL {
                continue;
            }
            let hidden = environment.material.layer.enable && at.is_some_and(|m| place > m);
            let node = if hidden {
                Err("below the Environment Material".to_owned())
            } else {
                texture(source.settled(layer), next, source, made, &mut notes, c)?
            };
            match node {
                Ok(node) => {
                    c.charge(size_of::<Node>() + node.name.len())?;
                    environment.layers.push(node);
                    out.nodes.insert(layer.id, next);
                    next += 1;
                }
                Err(why) => {
                    report.omit(left_out(&layer.kind, &why));
                    report_inside(layer, children, report);
                }
            }
        }
        out.list.push(Imported {
            name: layer_name(item).to_owned(),
            environment,
        });
    }
    report.notes.extend(notes.into_iter().map(|(_, note)| note));
    Ok(out)
}

/// The Environment Material among `layers` (top first) and its place. An
/// environment here has exactly one, at the bottom: the topmost that is
/// switched on counts. Without one the environment is black under its
/// layers, which a switched-off material gives.
fn material_of(
    layers: &[&RawItem],
    source: &Source,
    report: &mut Report,
) -> (Option<usize>, EnvironmentMaterialLayer) {
    let materials = || (layers.iter().enumerate()).filter(|(_, l)| l.kind == MATERIAL);
    let on = |l: &RawItem| number(source.settled(l), "enable") != Some(0.);
    let chosen = materials()
        .find(|(_, l)| on(l))
        .or_else(|| materials().next());
    for _ in 1..materials().count() {
        report.omit(left_out(MATERIAL, "a second one in the same environment"));
    }
    let Some((at, item)) = chosen else {
        let none = EnvironmentMaterialLayer {
            id: 0,
            name: ENVIRONMENT_MATERIAL_NAME.into(),
            layer: Layer {
                enable: false,
                ..Layer::default()
            },
            settings: Box::default(),
        };
        return (None, none);
    };
    let item = source.settled(item);
    let material = EnvironmentMaterialLayer {
        id: 0,
        name: layer_name(item).to_owned(),
        layer: source.converted(item.id).map_or_else(Layer::default, |p| {
            let mut layer = layer_of(p);
            layer.blend = blend_mode(p).unwrap_or_default();
            layer
        }),
        settings: Box::new(material_settings(item, report)),
    };
    (Some(at), material)
}

/// The environment item's own settings.
fn item_settings(item: &RawItem, environment: &mut Environment) {
    let set = |to: &mut bool, channel: &str| {
        if let Some(v) = number(item, channel) {
            *to = v != 0.;
        }
    };
    if let Some(v) = number(item, "radiance").filter(|v| v.is_finite()) {
        environment.intensity = v;
    }
    set(&mut environment.visible_to_camera, "visCam");
    set(&mut environment.visible_to_indirect, "visInd");
    set(&mut environment.visible_to_reflection, "visRefl");
    set(&mut environment.visible_to_refraction, "visRefr");
}

fn material_settings(item: &RawItem, report: &mut Report) -> EnvironmentMaterial {
    let mut m = EnvironmentMaterial::default();
    match text(item, "type") {
        None => {}
        Some("constant") => m.kind = EnvironmentType::Constant,
        Some("grad2") => m.kind = EnvironmentType::TwoColor,
        Some("grad4") => m.kind = EnvironmentType::FourColor,
        Some("overcast") => m.kind = EnvironmentType::Overcast,
        // Its sky isn't measured (LEV-93).
        Some(_) => report.omit("environment types not read yet (drawn as a 4 Color Gradient)"),
    }
    if text(item, "fogType").is_some_and(|fog| !fog.is_empty() && fog != "none") {
        report.omit("fog in environments");
    }
    for (color, channel) in [
        (&mut m.zenith, "zenColor"),
        (&mut m.sky, "skyColor"),
        (&mut m.ground, "gndColor"),
        (&mut m.nadir, "nadColor"),
    ] {
        for (value, part) in color.iter_mut().zip(["R", "G", "B"]) {
            let read = number(item, &format!("{channel}.{part}"));
            *value = read.filter(|v| v.is_finite()).unwrap_or(*value);
        }
    }
    for (exponent, channel) in [
        (&mut m.sky_exponent, "skyExp"),
        (&mut m.ground_exponent, "gndExp"),
    ] {
        let read = number(item, channel).filter(|v| v.is_finite() && *v >= 0.);
        *exponent = read.unwrap_or(*exponent);
    }
    m
}

/// A texture layer of an environment, or why it is left out.
fn texture(
    item: &RawItem,
    id: NodeId,
    source: &Source,
    made: &mut Made,
    notes: &mut Vec<(bool, String)>,
    c: &mut Control<'_>,
) -> Result<std::result::Result<Node, String>> {
    if !texture_import::is_texture(item) {
        return Ok(Err("inside an environment".into()));
    }
    let mut layer = preset_item(item, c)?;
    let sky = matches!(text(item, "effect"), None | Some("" | SKY_EFFECT));
    if sky {
        // The converter knows surface effects only; any plain colour one
        // reads the layer's settings the same way.
        layer
            .channels
            .insert("effect".into(), Value::Text("diffColor".into()));
    }
    let (mut kind, mut common) = match texture_import::convert(layer, id, source, made, notes, c) {
        Ok(converted) => converted,
        Err(why) => return Ok(Err(why)),
    };
    if let NodeKind::Texture(t) = &mut kind {
        if sky {
            t.effect = TextureEffect::EnvironmentColor;
        } else if !ENVIRONMENT_EFFECTS.contains(&t.effect) {
            made.forget(id);
            return Ok(Err("with a surface effect inside an environment".into()));
        }
        match &t.source {
            TextureSource::ImageMap { .. } => made.on_the_sky(id),
            TextureSource::Constant { .. } => {}
            TextureSource::Procedural(_) | TextureSource::Gradient(_) => {
                let note = format!(
                    "{}: kept, but not drawn in an environment yet",
                    item.label()
                );
                notes.push((true, note));
            }
            _ => {
                made.forget(id);
                return Ok(Err("inside an environment".into()));
            }
        }
    }
    common.opacity = common.opacity.clamp(0., 1.);
    Ok(Ok(Node {
        id,
        parent: None,
        name: layer_name(item).to_owned(),
        layer: common,
        kind,
        extras: Default::default(),
    }))
}

/// Puts the environments in the scene, the newest last.
pub(super) fn add(scene: &mut crate::Scene, list: Vec<Imported>, report: &mut Report) {
    if list.is_empty() {
        return;
    }
    report
        .notes
        .push(format!("{} environments imported", list.len()));
    for Imported { name, environment } in list {
        let id = scene.next_id;
        scene.next_id += 1;
        let name = scene.free_name(&name);
        scene.items.push(crate::Item::from(crate::ItemData {
            id,
            name,
            visible: true,
            environment: Some(Box::new(environment)),
            ..Default::default()
        }));
    }
}

/// Lists what the sky's pictures and their locators hold that isn't drawn.
pub(super) fn report_placing(scene: &crate::Scene, report: &mut Report) {
    let environments = scene.items.iter().filter_map(|i| i.environment.as_ref());
    for node in environments.flat_map(|e| &e.layers) {
        let NodeKind::Texture(t) = &node.kind else {
            continue;
        };
        let TextureSource::ImageMap { settings, .. } = &t.source else {
            continue;
        };
        if adjusts(settings) {
            report.omit("adjustments of a sky's picture, such as Gamma (kept, not drawn yet)");
        }
        if let Some(id) = t.locator {
            report_locator(scene, id, report);
        }
    }
}

/// Whether `settings` change the picture's colours.
fn adjusts(settings: &ImageSettings) -> bool {
    let plain = ImageSettings::default();
    let colours =
        |s: &ImageSettings| [s.low_value, s.high_value, s.gamma, s.brightness, s.contrast];
    let switches = |s: &ImageSettings| [s.invert_red, s.invert_green, s.invert_blue, s.clamp];
    colours(settings) != colours(&plain)
        || switches(settings) != switches(&plain)
        || settings.swizzle != plain.swizzle
}

fn report_locator(scene: &crate::Scene, id: u64, report: &mut Report) {
    let (Some(settings), Ok(world)) = (scene.texture_locator(id), scene.world_matrix(id)) else {
        return;
    };
    let spherical = settings.projection == Projection::Spherical;
    if !spherical && settings.projection != Projection::LightProbe {
        report.omit("sky projections besides Spherical and Light Probe (drawn as Spherical)");
    }
    if spherical && (settings.repeat != [1.; 2] || settings.uv_rotation != 0.) {
        report.omit("repeats and picture rotation on a sky");
    }
    if spherical && world.w_axis.truncate().length() > SAME {
        report.omit("positions of a sky's texture locator (they bend its picture)");
    }
    let sides = [world.x_axis, world.y_axis, world.z_axis].map(|a| a.length());
    let uneven = (sides.iter()).any(|s| (s - sides[0]).abs() > SAME * sides[0]);
    let turned = !(scene.sky_turn(id)).abs_diff_eq(glam::DMat3::IDENTITY, SAME);
    if uneven && (spherical || turned) {
        report.omit("uneven sizes of a sky's texture locator (they stretch its picture)");
    }
}

/// How far apart two sizes or turns read from 32-bit numbers may be and
/// still count as the same.
const SAME: f64 = 1e-5;
