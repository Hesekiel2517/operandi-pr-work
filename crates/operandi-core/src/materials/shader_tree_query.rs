//! `operandi.shader.tree`: the Shader Tree's layers as JSON, for scripts
//! and kits (docs/guide/src/kits/materials.md). A kit that converts a
//! scene into its own materials finds the Material Groups to put them in
//! (by polygon tag) and the layers it made (by kit kind), then adds them
//! with `operandi.shader.create`, `operandi.shader.addGroup` and sets their
//! values with `item.channel ... layer:<id>`.
use crate::shader_tree::{NodeKind, ShaderTree};
use serde_json::{Map, Value, json};

/// The handler behind the registry entry: a query changes nothing.
pub fn run(
    _: &mut crate::Editor,
    _: &str,
    _: &Map<String, Value>,
) -> Result<Option<crate::Command>, String> {
    Ok(None)
}

/// `operandi.shader.tree`: every layer, top row first, with its id,
/// parent, depth, name, type and Enable; a Material Group also its tag
/// type and tag, a kit's material its kind (`<kit>.<name>`).
pub fn answer(
    e: &crate::Editor,
    name: &str,
    _: &Map<String, Value>,
) -> Option<Result<String, String>> {
    if name != "operandi.shader.tree" {
        return None;
    }
    Some(Ok(
        json!({ "layers": layers(&e.scene.render_shader_tree()) }).to_string(),
    ))
}

/// The rows of [`answer`].
pub fn layers(tree: &ShaderTree) -> Vec<Value> {
    tree.rows(&|_| false)
        .into_iter()
        .map(|(n, depth)| {
            let mut row = json!({
                "layer": n.id,
                "parent": n.parent,
                "depth": depth,
                "name": n.name,
                "type": n.type_label(),
                "enable": n.layer.enable,
                "library": tree.in_library(n.id),
            });
            if let NodeKind::Group(g) = &n.kind {
                row["tag_type"] = json!(g.tag_type.label());
                row["tag"] = json!(g.tag.label());
            }
            if let Some(kit) = n.extras.kit.as_deref() {
                row["kit"] = json!(kit.kind);
            }
            row
        })
        .collect()
}
