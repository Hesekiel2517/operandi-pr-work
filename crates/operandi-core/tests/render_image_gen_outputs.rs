//! Image generation outputs (native v131): Material ID, Line Art, a normal
//! output's Normal Space, and Render > Add Image Generation Outputs.
use operandi_core::render_outputs::{NormalSpace, OutputSettings, material_color, segment_color};
use operandi_core::shader_tree::{NewLayer, NodeKind, OutputEffect, ShaderTreeEdit};
use operandi_core::{Command, Editor, persistence};

const NAME: &str = "operandi.render.addImageGenOutputs";

fn version(e: &Editor) -> u64 {
    let bytes = persistence::encode(&e.scene).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    v["version"].as_u64().unwrap()
}

fn outputs(e: &Editor) -> Vec<(String, OutputEffect, OutputSettings)> {
    let tree = &e.scene.shader_tree;
    tree.nodes
        .iter()
        .filter_map(|n| match n.kind {
            NodeKind::RenderOutput(effect) => {
                Some((n.name.clone(), effect, tree.output_settings(n.id)))
            }
            _ => None,
        })
        .collect()
}

fn run(e: &mut Editor) -> Result<Option<Command>, String> {
    operandi_core::command_line::command_for_line(e, NAME).expect("a known command")
}

#[test]
fn the_new_outputs_and_settings_take_version_131_only_when_used() {
    let mut e = Editor::default();
    assert!(version(&e) < 131, "a scene without them keeps its number");
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::RenderOutput(OutputEffect::LineArt),
        selected: None,
    }))
    .unwrap();
    let id = e.scene.shader_tree.next_id - 1;
    assert_eq!(e.scene.shader_tree.get(id).unwrap().name, "Line Art Output");
    assert_eq!(version(&e), 131);
    // A setting alone needs it too; older files load with the defaults.
    let s = OutputSettings {
        normal_space: NormalSpace::Camera,
        ..Default::default()
    };
    assert!(s.needs_v131() && !OutputSettings::default().needs_v131());
    let old: OutputSettings = serde_json::from_str("{\"gamma\": 2.0}").unwrap();
    assert_eq!(old.normal_space, NormalSpace::World);
    assert_eq!(old.line_width, 1.);
    assert_eq!(old.crease_angle, 30.);
    // Line Width through item.channel, as the panel edits it.
    let line = format!("item.channel line_width 3 layer:{id}");
    let command = operandi_core::command_line::command_for_line(&mut e, &line)
        .unwrap()
        .unwrap()
        .unwrap();
    e.dispatch(command).unwrap();
    assert_eq!(e.scene.shader_tree.output_settings(id).line_width, 3.);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.shader_tree.output_settings(id).line_width, 3.);
    // Older versions refuse the file cleanly.
    let text = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    let older = text.replacen("\"version\": 131", "\"version\": 130", 1);
    assert!(persistence::decode(older.as_bytes()).is_err());
}

#[test]
fn add_image_gen_outputs_is_one_step_and_keeps_outputs_already_there() {
    let mut e = Editor::default();
    let before = outputs(&e).len();
    let steps = e.history.undo.len();
    assert!(matches!(run(&mut e), Ok(None)));
    assert_eq!(e.history.undo.len(), steps + 1, "one undo step");
    assert_eq!(
        e.history.undo.last().unwrap().label,
        "Add Image Generation Outputs"
    );
    let added: Vec<_> = outputs(&e)
        .into_iter()
        .filter(|(n, _, _)| n.starts_with("Image Gen: "))
        .collect();
    let effects: Vec<OutputEffect> = added.iter().map(|(_, e, _)| *e).collect();
    use OutputEffect as O;
    assert_eq!(
        effects,
        [
            O::Depth,
            O::ShadingNormal,
            O::MaterialId,
            O::SegmentId,
            O::LineArt,
            O::DiffuseColor
        ]
    );
    let depth = &added[0].2;
    assert!(depth.remap && depth.normalize && depth.format == "PNG (16-bit)");
    assert_eq!(added[1].2.normal_space, NormalSpace::ImageGeneration);
    assert!(added[2..].iter().all(|(_, _, s)| s.format == "PNG (8-bit)"));
    assert_eq!(added[0].0, "Image Gen: Depth");
    // A second run adds nothing: an error, no step.
    let steps = e.history.undo.len();
    assert!(run(&mut e).is_err());
    assert_eq!(e.history.undo.len(), steps);
    // Undo takes all six away.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(outputs(&e).len(), before);
}

#[test]
fn material_colours_are_per_material_not_per_item() {
    assert_eq!(material_color("Wood"), material_color("Wood"));
    assert_ne!(material_color("Wood"), material_color("Metal"));
    assert_ne!(segment_color(3, "Wood"), segment_color(4, "Wood"));
    assert!(OutputEffect::MaterialId.is_data() && OutputEffect::LineArt.is_data());
}
