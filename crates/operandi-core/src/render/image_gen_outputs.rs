//! Render > Add Image Generation Outputs (image generation outputs, native
//! v131): the Render Outputs an image generator is conditioned with, set
//! up in one step. Depth (white near, black far, normalized to the
//! picture), Shading Normal in the Image Generation space, Material ID,
//! Segment ID, Line Art and Diffuse Color, each named "Image Gen: <kind>"
//! and saved as a PNG. Outputs already there under those names are left
//! as they are. One undo step for the whole command.
use crate::render_outputs::{NormalSpace, OutputSettings};
use crate::shader_tree::{NewLayer, NodeKind, OutputEffect, ShaderTreeEdit};
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};

/// The command's name (an Operandi command: not in the reference map).
pub const NAME: &str = "operandi.render.addImageGenOutputs";
/// Its undo label and menu entry.
pub const LABEL: &str = "Add Image Generation Outputs";
/// The added outputs' names start with this.
pub const PREFIX: &str = "Image Gen: ";
/// The file format each added output saves as: 8-bit, what image
/// generators read (the Format row's label).
const FORMAT: &str = "PNG (8-bit)";
/// Depth's: 16-bit, so a deep scene keeps smooth steps.
const DEPTH_FORMAT: &str = "PNG (16-bit)";

/// The registry's handler: runs it, nothing left to dispatch.
pub(crate) fn run(
    e: &mut Editor,
    _name: &str,
    _args: &Map<String, Value>,
) -> std::result::Result<Option<Command>, String> {
    add_image_gen_outputs(e)?;
    Ok(None)
}

/// The outputs the command adds, with their settings.
pub fn image_gen_outputs() -> Vec<(OutputEffect, OutputSettings)> {
    let png = OutputSettings {
        format: FORMAT.to_owned(),
        ..Default::default()
    };
    let depth = OutputSettings {
        format: DEPTH_FORMAT.to_owned(),
        remap: true,
        normalize: true,
        ..Default::default()
    };
    let normal = OutputSettings {
        normalize: true,
        normal_space: NormalSpace::ImageGeneration,
        ..png.clone()
    };
    vec![
        (OutputEffect::Depth, depth),
        (OutputEffect::ShadingNormal, normal),
        (OutputEffect::MaterialId, png.clone()),
        (OutputEffect::SegmentId, png.clone()),
        (OutputEffect::LineArt, png.clone()),
        (OutputEffect::DiffuseColor, png),
    ]
}

/// An added output's name.
pub fn output_name(effect: OutputEffect) -> String {
    format!("{PREFIX}{}", effect.label())
}

/// Adds the outputs; returns how many it added.
pub fn add_image_gen_outputs(e: &mut Editor) -> Result<usize> {
    let have: Vec<String> = e
        .scene
        .shader_tree
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::RenderOutput(_)))
        .map(|n| n.name.clone())
        .collect();
    let start = e.history_mark();
    let mut added = 0;
    // Each new layer goes on top: added last to first, the list reads in
    // `image_gen_outputs`' order.
    for (effect, settings) in image_gen_outputs().into_iter().rev() {
        let name = output_name(effect);
        if have.contains(&name) {
            continue;
        }
        let before = output_ids(e);
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::RenderOutput(effect),
            selected: None,
        }))?;
        let id = output_ids(e)
            .into_iter()
            .find(|i| !before.contains(i))
            .ok_or("The new output wasn't added")?;
        let mut node = e
            .scene
            .shader_tree
            .get(id)
            .cloned()
            .ok_or("The new output wasn't added")?;
        node.name = name;
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
            node,
            continuing: false,
        }))?;
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetOutput {
            node: id,
            settings: Box::new(settings),
            continuing: false,
        }))?;
        added += 1;
    }
    if added == 0 {
        return Err("The scene already has every image generation output".into());
    }
    crate::command_exec::fold_steps(e, start, LABEL);
    Ok(added)
}

fn output_ids(e: &Editor) -> Vec<u64> {
    e.scene
        .shader_tree
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::RenderOutput(_)))
        .map(|n| n.id)
        .collect()
}
