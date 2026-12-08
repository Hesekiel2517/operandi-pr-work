//! Tests for new layers' default channels and lights.
use super::*;
use operandi_core::shader_tree::NewLayer;

/// Closing a scene with a Shader Tree layer selected, then Add Layer
/// in the next scene: the new layer goes in at the top level instead
/// of under itself (the stale id is the next id), and the tree stays
/// valid.
#[test]
fn add_layer_after_closing_a_scene_with_a_selection() {
    let mut app = Operandi::empty();
    for _ in 0..2 {
        let node = added(&mut app, NewLayer::ImageMap);
        app.shading.selected = vec![node.id];
    }
    let stale = app.shading.selected.clone();
    app.close_active_scene();
    assert_eq!(app.shading.selected, stale, "the selection lingers");
    app.shading_add(NewLayer::ImageMap);
    let tree = &app.editor.scene.shader_tree;
    tree.validate().unwrap();
    assert!(
        tree.nodes.iter().all(|n| n.parent != Some(n.id)),
        "{:?}",
        app.status
    );
}

fn added(app: &mut Operandi, layer: NewLayer) -> Node {
    app.run(Command::ShaderTree(ShaderTreeEdit::Add {
        layer,
        selected: None,
    }));
    let tree = &app.editor.scene.shader_tree;
    tree.nodes
        .iter()
        .max_by_key(|n| n.id)
        .cloned()
        .expect("the new layer")
}

fn lights(node: &Node, base: bool) -> Vec<(&'static str, bool)> {
    let mut fresh = node.clone();
    fresh.kind = node.kind.defaults(base).expect("defaults");
    let defaults = channel_defaults(fresh.channels());
    let mut node = node.clone();
    node.channels()
        .into_iter()
        .map(|(name, c)| {
            let d = defaults.iter().find(|(n, _)| *n == name).unwrap();
            (name, channel_value(&c) != d.1)
        })
        .collect()
}

/// CH-Q1: a new layer shows every light at the default; a changed
/// channel lights; Reset to Default puts the default back, one step.
#[test]
fn new_layers_start_at_default_and_reset_restores() {
    let mut app = Operandi::empty();
    for kind in [NewLayer::Material, NewLayer::Constant, NewLayer::ImageMap] {
        let node = added(&mut app, kind);
        assert!(
            lights(&node, false).iter().all(|(_, changed)| !changed),
            "{kind:?}: {:?}",
            lights(&node, false)
        );
    }
    let mut node = added(&mut app, NewLayer::Material);
    for (name, c) in node.channels() {
        if name == "Diffuse Color" {
            set_channel(c, &ChannelValue::Vector([1., 0., 0.]));
        }
    }
    let changed: Vec<_> = lights(&node, false)
        .into_iter()
        .filter(|(_, c)| *c)
        .map(|(n, _)| n)
        .collect();
    assert_eq!(changed, ["Diffuse Color"]);
    app.run(Command::ShaderTree(ShaderTreeEdit::Replace {
        node: node.clone(),
        continuing: false,
    }));
    let steps = app.editor.history.undo.len();
    let mut fresh = node.clone();
    fresh.kind = node.kind.defaults(false).unwrap();
    let defaults = channel_defaults(fresh.channels());
    for (name, c) in node.channels() {
        if name == "Diffuse Color" {
            let d = &defaults.iter().find(|(n, _)| *n == name).unwrap().1;
            set_channel(c, d);
        }
    }
    app.run(Command::ShaderTree(ShaderTreeEdit::Replace {
        node: node.clone(),
        continuing: false,
    }));
    assert_eq!(app.editor.history.undo.len(), steps + 1);
    assert!(lights(&node, false).iter().all(|(_, c)| !c));
}
